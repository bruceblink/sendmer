# E13.1-A7.4 v0.14.0 已验证 Grant 后、第二次接收前的撤销边界

状态：新增确定性真实链路测试候选，尚待最新 head CI 验收。
基线 PR #41 head 8b216b15b585f4adcb9727fdbd9ab7557bf6b4d8。

## 1. 已有 A7.3 验收与 CI 修复

原 head d53207be8304c0f3565e2bbe9e8e3d481408c313 的根二进制测试
经由私有 import 间接引用 Decision 和 FileSummary，
触发 E0603 并导致编译门禁失败。改为从实际定义模块
invitation::admission::consent 导入。未改变公开可见性及生产行为。
修复提交 8b216b15b585f4adcb9727fdbd9ab7557bf6b4d8。
该准确 head 的普通 CI 48444436913 已完成 17/20 个成功 job，
包括 Rust 1.91、lint、check-deps 和 Linux GNU stable。
剩余三个 job 当时未完成，不能标记全矩阵通过。
PAKE CI 48444436905 已完成四个平台/工具链 job 且成功。
Linux GNU stable job 148804261716 的实际日志确认：
五项 Core recovery evidence 回归及四项 A7.3 端到端测试均通过。
根库 238 项、根二进制 106 项、旧 CLI 35 项测试通过；
原精确 missing-range provider 证据也通过。以上证据只属于该 head。

## 2. 新增边界场景

原接收流程在 verify_resume_grant 后已调用 wire.boundary()。
新增 test-only receiver fixture 入口，使测试能在实际验证原 sender
签名之后、下一次 wire.boundary 与第二次 Core 之前精确暂停。
生产入口仍使用固定 no-op；不暴露新的生产参数、任意 Grant、
授权回调或故障注入开关。保持原期限、加密 Ticket、验证与配额顺序。
不改变已验证 Grant 的语义，不声称远端撤销与数据发送构成原子事务。

新的 RevokeAfterGrant 场景：
1. 实际第一次 checked Core 发生传输 idle Timeout，完成清理，
   独立真实 FsStore 重开并保存 missing。
2. 原发送端发放一次性已签名 Grant；原接收端严格验证该签名。
3. 接收端在测试屏障暂停，发送端撤销原 publication，等待控制交换
   返回 Revoked，关闭原实际 provider 并确认关闭后释放屏障。
4. 接收端必须在第二 Core 调用前观察原连接关闭，返回 Closed。
   实际 Started/terminal 计数各为 1；原 provider 的真实 data GET
   计数为 1；部分缓存仍能独立重开；不存在最终文件；
   Registry 保持 Revoked，不能恢复原授权。

所有五个场景新增 Core Started 计数；Grant 前或已验证 Grant 后的
撤销都必须严格禁止第二次 Core 开始，不只检查没有第二 GET。
其余恢复成功、恢复中撤销及导出后撤销必须分别具有两个 Started。
独立 provider 与 missing-range 检查移至专用测试子模块，
避免 600 文件行/120 函数行门禁超限。未修改原 throttle、期限或断言。

## 3. 实际验收状态

Sprite 根及独立候选 Rustfmt、173 文件代码规模门禁、5 项门禁自测、
4 个邀请样本及 1 个指纹向量、Git diff --check 已通过。
本地直接编译使用上一已锁定图的 fingerprint-matched rlib 和 /tmp
输出目录；仍在读取原依赖目录时发生不可中断 I/O 等待，已停止。
该尝试针对 import 修复 head，未取得本次新增边界用例编译或运行证据。
新增测试待最新准确 head 的完整 CI 和代码审查，不合并、不发布。
仍需生产 PreparedSender/Worker 的实际故障恢复、运行中撤销和
资源租约/有序 join 的专项验收，再开放正式 CLI 恢复参数。
