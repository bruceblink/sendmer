# E13.1-A11.1 v0.14.0 最终安全审查：发送资源严格结算

状态：独立修复候选，待最新准确 head 完整 CI。
Windows 原生控制台 PR #48 的准确 head
f62436dc4994a4e1582e4025808b7cb64f825753，
常规 CI 48495365972 20/20、PAKE CI 48495365900 4/4。
根 MSVC stable job 148976317530、GNU stable job 148976317535 的
实际 ConPTY 步骤成功，独立 Windows candidate job 148976197607
实际 17 项交互场景成功。Rebase 合并 main
0d33c6c1d99526fbaa303b6e13d70d44e383ea4f，
Git Tree 1e4563697bfa3550c4f692cb73e4bcd6865a6ce2 完全一致。
本切片从该已验收 main 开始。

## 1. 审查发现与修复边界

旧 SendResult::shutdown_resources 将真实路由关闭结果作为返回值，
但对临时目录清理错误只记警告。旧直接 Ticket/目录发送接口已有
明确兼容测试要求，不能在本次邀请发布中无意改变该语义。
邀请 PreparedSender Worker 的结算此前调用相同旧接口，
因此若路由成功关闭但临时目录删除失败，可能报告完整 Completed
或 Cancelled，且 Worker.join 将结果当成成功结算。
这是实际代码路径发现，并非已观测用户数据泄漏或故障发生率。

最小修复将原资源关闭过程的两个实际结果分开保留：
- 同一有序过程停止 expiry task、唤醒 provider throttle、释放
  TempTag、执行原 10 s 路由关闭门禁、释放 router/progress/store
  句柄，再执行原 sender-owned 目录删除。
- 原公开 SendResult::shutdown/cancel、SendHandle::close/cancel
  与准备阶段原失败结算继续走原兼容策略。
- 新增隐藏的 SendHandle::close_checked/cancel_checked，
  仅供邀请组合调用。路由关闭与实际临时目录清理都必须成功；
  原 NotFound 幂等语义保留。多个步骤失败时保留第一个错误。
  失败只产生原固定脱敏 Internal/Finalizing/nonretryable Failed
  终态，不产生 Completed 或 Cancelled。
- 原 PreparedSender Worker 使用 checked 方法。清理错误传播为
  ControlError::Cleanup，由既有 Worker.join 关闭 service budget，
  不允许以清理失败状态启动下一工作；真实 worker 结束后才释放
  原 share lease。签名 receipt 不因此被伪造或重复发送，
  已经在接收端提交的文件不会因发送端本地清理失败被回滚。

未修改网络期限、协议、签名、缓存资格、原授权终态和资源上限。
本修复仅保证可观测的路由关闭与目录清理结果；上游
iroh-blobs BlobsProtocol::shutdown 自身只记录 store.shutdown
错误而不返回错误，不能据此声称已独立证明所有上游后台任务的
durability。此前实际资源回收、断网和 Worker join 证据继续保留。
不修改上游协议或为旧 API 引入新错误语义。

## 2. 实际回归

新增两个 Core 测试：checked close 与 checked cancel。
真实准备临时普通文件及发送 handle，替换 crate-private cleanup
目标为测试自身拥有的普通文件，保留原实际 store 和 router；
调用真实关闭及文件系统 remove_dir_all，而非注入合成返回值。
要求实际 endpoint 已关闭、清理返回错误、fixture sentinel 内容不变、
唯一原 Started 和同会话固定 Failed/Finalizing 终态；
测试明确删除其原 sender-owned 临时目录。
该替换仅存在于 crate 内部测试，不新增生产故障注入开关。
此前旧 finalize_sender_shutdown 兼容断言继续保留，
现有真实邀请成功、拒绝、撤销、到期及弱网用例均继续执行。

本地以 Rust 1.91.0 和 1.99.1 实际编译独立标准库文件系统探针，
两个均观测 remove_dir_all 普通文件返回 NotADirectory，
sentinel 保持不变。该探针只证明故障 fixture 的本地文件系统行为，
不是新增完整 Core 运行证据。根/候选/原型 Rustfmt、
183 文件规模门禁、5 项门禁自测、协议样本和指纹向量及
git diff --check 通过。既有 Sprite 共享依赖 I/O 阻塞仍为完整
本地构建限制，不重复启动无效 Cargo 编译；新增完整测试待远端。

## 3. 剩余最终发行门禁

本切片合并后收敛最终普通安全审查证据、统一 v0.14.0 版本与
双语说明，并执行五个目标的无上传发行演练。真实 Windows
native console 验收已完成；其他平台的独立数据断网及真实跨设备
网络仍是明确的证据限制，不宣称系统级安全认证。
正式 Tag 和 immutable Release 仅在全部前置门禁通过并进入
正式发布授权流程后创建，不提前上传任何发行资产。

本轮只读预核查：远端 v0.14.0 Tag 不存在，crates.io 0.14.0
HTTP 404、0.13.0 HTTP 200；根 Cargo.toml 与三个 Cargo.lock
的 sendmer 仍统一为 0.13.1。未认证 immutable releases 查询 HTTP 401，
不能推断设置是否启用，仍需有权只读证据。
现有 release-version、release-assets、release-notes 与
install-target 契约通过，非五目标实际构建、签名或发布验收。


## 4. 最终 A11.1 验收与合并（2026-12-10）

PR #49 准确 head 1429ecf7fe4a9247e825af1dd5b6274afe70945d
常规 CI 48497250529 20/20、PAKE CI 48497250539 4/4 通过。
Linux GNU stable 148982475929、macOS ARM64 stable 148982476188、
Windows GNU stable 148982475862 实际 checked close/cancel
文件系统错误回归成功。Linux 独立 QUIC 弱网和原 native console
门禁保留。Rebase 合并 main 0eb797d2fc8fbe033cae37d07e9a9d0c2842b178，
Git Tree b54a64371fcaff22e75482013a67e1b5527836f6 一致。
继续 0.14.0 版本收敛与无上传发行演练。
