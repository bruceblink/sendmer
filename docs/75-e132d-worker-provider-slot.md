# E13.2-D：原 Worker 与真实 provider 槽结算测试原型

状态：测试专用候选，2026-12-15。生产目录网络恢复仍禁用。
基线 main：`2e723afa0183d717c7212cbc98636814dd7502e2`；
Git Tree：`535f9ae85527ca5c96525d42f34c3e24d45d1cc0`。
[原 Registry 控制](74-e132d-registry-control-ownership.md) ·
[实际控制连接](73-e132d-live-control-lifecycle.md) ·
[Core 证据](67-e132d-directory-core-recovery-evidence.md)。

## 1. 范围与所有权

测试专用 bridge 在原 SMI4 测试连接完成实际 Registry PAKE 认证后，
调用现有 Worker::start、原 Wire 的 Budget 和 Stop、实际 TM1 目录准备。
摘要来自实际 Worker，原目录双方批准及 Registry accept 后才调用
真实 Worker Issue 命令，使用原加密 Ticket 与根校验；Ticket 明文按值零化。
接收方在独立子进程中建立原 SMI4 控制连接，使用自己已批准的摘要和
已解密原 Ticket 进行实际 Core 校验接收。子进程只通过 stdin 取得可信 pin
和短口令；地址及测试目录由环境传入，不经 stdin、环境或标记文件传递 Ticket。
独立进程使用原有进程级 iroh 身份，不修改生产身份生成逻辑。
只在测试构建接入该 bridge，不改变生产命令、帧、默认配置或许可状态机。

原 Worker 使用其 Share 租约并保持原控制连接；同一所有者持有实际
Registry Session、Wire 和已协商能力。等待容量复用 Worker::await_resume_slot；
前后核对原 Session、原 Context、Wire 边界及 Worker 存活。
正常撤销同时停止原 Registry 和 Wire/Worker。仅 Registry 撤销的负向
对照在真实槽解除后由后置 Registry 检查拒绝；不宣称仅 Registry 撤销
能独立中断尚在占用的 provider 槽等待，既有绝对期限仍约束等待。

## 2. 三项实际目录回归

测试使用两个真实文件，其中一个超过 4 MiB；限制上传速率并通过进度事件
及有界进程间标记同步，保持接收 Core、真实连接及 provider 槽占用。
只在新测试中明确接收总字节配额，旧夹具 1024 字节配额不变。
读取 Worker 的实际 busy 观察值而非模拟 capacity；正处于占用时
双方实际连接/Share 租约未释放，无等待结果，无额外控制帧。
取消并释放进度门闩后，实际 Core 返回失败，不能提交输出。

- 实际槽释放：等待结束仅表示容量可用，不能视为恢复许可。
- 仅撤销 Registry：原 socket 暂存活，但真实槽释放后拒绝 accepted 状态。
- 正常撤销：原 Registry 撤销及 Wire/Worker 停止，拒绝等待结果。
原 Worker 检查式取消与 join 后，Share 和原控制连接仍持有至所有者 Drop；
最终双方计数归零，输出没有提交，发送端仅一个取消终态，
原已接受 Registry 不能重新准入。

## 3. 仍待完成

不发送恢复 request/grant，不调用 Registry::grant_resume，
不新增第二次 Core 接收、生产 SMI4 入口或恢复权限。
下一切片单独审查原一次签名许可及真实 Core 凭证消费、失败与期限竞争。
按全量候选 20+4、Rebase、独立 main 8+1 顺序验收。
不进入 E13.2-E，不创建 Tag 或 Release。

## 4. 本地调试记录

首次专项因旧夹具 1024 字节限制拒绝真实目录摘要，已将新测试配额独立声明。
第二次专项未到达部分传输点；诊断复现 Core 错误：
`Connecting to ourself is not supported`。原因是原 iroh 同进程端点身份复用。
改用独立接收子进程（沿用既有跨进程测试机制），不改变生产身份、provider 容量或安全策略。

修正后的跨进程专项回归：3/3 父测试及对应 3/3 独立子进程通过。
随后 core-transfer 全量回归：154 通过、0 失败、2 个仅供父测试调用的
独立子进程夹具按预期忽略。严格 Clippy 随后发现新测试的事件互斥锁
释放时机问题，已显式释放；最终候选的全量测试与严格 Clippy 需要重新验收。
四个工作区 rustfmt、238 个 Rust 文件规模限制（600/120）、CI 策略、
版本一致性、设计夹具、12 个恢复向量和 184 个文档相对链接检查通过。
最终以候选提交的全量 CI、主线独立复验及 PR 审计为准；本记录不构成合并许可。
