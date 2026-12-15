# E13.2-D：原控制连接一次性签名许可与取消凭证拒绝测试原型

状态：测试专用候选，2026-12-15。生产目录网络恢复仍禁用。
基线 main：76181717eefa2194c260c80abfd0102137e71afb；
Git Tree：7047a71fb65bb63ac4d2f48266f54b6d11e6da6d。
[原 Worker 和 provider 槽](75-e132d-worker-provider-slot.md) ·
[原认证会话签名绑定](72-e132d-authenticated-capability-binding.md) ·
[Core 本地凭证](67-e132d-directory-core-recovery-evidence.md)。

## 1. 顺序与边界

仅测试 profile SMI4 下新增候选类型 18/19（请求/许可，各 64 字节签名）。
复用固定长度有界 Wire、完整原签名绑定（非旧单文件用途）、原 Registry Session
与原实际 Worker。读取唯一预期帧前检查原期限、会话和 Worker 存活；
在完整读取后验签，之后等待真实 provider 容量并复验原会话、Wire、Worker；
原 Registry::grant_resume 原子消费后才签署并写出 grant。
无效签名不消耗许可；原子消费后失败不回滚。未发送 grant 时对方不能凭容量
或本地签名猜测授权。正常撤销同时停止 Registry 与 Wire；仅 Registry 撤销
在槽释放后拒绝原状态。保留原绝对期限，没有重置认证或重新交付 Ticket。

## 2. 测试及信任边界

新增发送端四项专项：实际跨进程目录传输的槽占用中提前发送一个合法签名请求，
等待槽释放后仅首次 grant，原请求重放拒绝；同样的真实槽等待中仅撤销 Registry，
以及正常控制撤销，均不得获得 grant；另用实际 Worker 原批准会话测试篡改请求，
证明 Registry 单次许可尚未消费（测试末尾直接消费仅作断言，不向 peer 交付）。

前三项中的签名请求由明确的**不可信测试 peer** 在真实 Core 尚未结算时发送；
它不是合规接收端请求构造器。peer 能签名不等于其本地确实发生可恢复的超时。
其实际第一次 Core 使用持久缓存和显式 recoverable seam，用户取消后必须
失败且没有 DirectoryRecoveryEvidence，目标不提交；没有任何第二次 Core 调用。
正向 grant 路径只验签或重放，绝不将该取消结果当作恢复资格。
原 PR #85 三项真实槽回归也改用该明确取消凭证拒绝检查。
测试子进程仍独立 iroh 身份，Ticket 仍只经原加密控制交付。

## 3. 剩余门禁

真实合规接收端必须仅在实际可重试空闲超时、严格资源清理、独占缓存复验
返回不可克隆 DirectoryRecoveryEvidence 后，才在原控制连接发送 request。
验签及期限和连接复验后按值消费，另行验收实际第二次缺失范围 GET、
拒绝/超时/撤销及失败不再恢复。不能借不可信 peer 的有效签名替代真实凭证。
生产协议、默认行为、单文件恢复、权限、依赖和发布版本均不改变。
全量候选 20+4、Rebase、独立 main 8+1；不进入 E13.2-E，不发布。

## 4. 候选初始检查

四个 Rust 工作区 rustfmt、239 个 Rust 文件规模限制（600/120）、CI 策略、
版本、4 个设计样本及 1 个指纹向量、12 个恢复向量、189 个相对文档链接、
双语 README 各 15 项 ToDo、Git diff 检查通过。
Linux Sprite 专项编译因磁盘 I/O 等待尚未完成，不计为通过。
候选必须以实际专项日志、全量测试与严格 Clippy 验收为准。

## 5. 最终验收（2026-12-15）

PR [#86](https://github.com/bruceblink/sendmer/pull/86)：候选
9ce02574d958ee64d71cae8e2364014eb7409c50；
Rebase main 37ff706a869790b1420e915fe6686c4a1a841415；
两者 Git Tree 均为 f84d7b539e8c52c99ee69b6cef721da3035908ea。
[候选常规](https://github.com/bruceblink/sendmer/actions/runs/49463879325) 20/20，
[候选 PAKE](https://github.com/bruceblink/sendmer/actions/runs/49463879209) 4/4
（首次 macOS 作业取消，单项复跑通过）；
[独立 main](https://github.com/bruceblink/sendmer/actions/runs/49482249427) 8/8，
[独立 main PAKE](https://github.com/bruceblink/sendmer/actions/runs/49482249708) 1/1。
四项新增专项在原生三平台及独立 PAKE 实际日志均通过。
本地 Sprite 编译长期停滞，终止且不计入通过。
[审计记录](https://github.com/bruceblink/sendmer/pull/86#issuecomment-7726438876)。
远程已清理分支。下一切片见 [77](77-e132d-honest-directory-recovery.md)。
