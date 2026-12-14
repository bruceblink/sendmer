# E13.2-D：真实认证控制连接生命周期测试原型

状态：测试专用原型已通过候选及独立主线验收，2026-12-14。生产目录网络恢复仍禁用。
基线 main：`426b8d1b656e149e2b6695a617b076a72b33ff27`，
Git Tree：`055afa6f16593d6fe9b18996f76df2cc7a41811f`。
[认证能力绑定](72-e132d-authenticated-capability-binding.md) ·
[独立 bootstrap](71-e132d-recovery-bootstrap-profile.md) ·
[原会话授权](69-e132d-directory-resume-authorization.md) ·
[Core 恢复证据](67-e132d-directory-core-recovery-evidence.md)。

## 1. 目标与范围

在同一真实 loopback TCP 连接上，从候选 SMI4 bootstrap 完成 PAKE、
原目录摘要 AEAD 加密、双方批准、加密 Ticket 交付、接收端根校验，
到双方签名能力记录交换。保留原身份、Context、批准、Ticket 信封摘要
和能力绑定，不使用另一个连接或重新认证。

复用现有 Wire 的非阻塞读写、绝对单调期限、撤销/关闭检查及 Drop 清理，
复用真实 Budget 的 connection 和 KSF 租约。仅在 cfg(test) 中加入适配器
和原 Wire 的有限原始字节读写测试入口；生产 SMI3 解析器、帧、默认配置、
授权及资源所有权逻辑不变。新测试使用独立 CandidateOwner，
并非真实 Registry 的邀请所有者或 publication/attempt 准入。

## 2. 实际候选控制交换

测试用 SMI4 帧仍采用 4 字节 magic、1 字节 Kind、4 字节大端长度。
已验证的 bootstrap 帧不变；本轮实验扩展仅用于测试：

- DirectorySummary（15）：127 字节，12 字节 nonce + 99 字节摘要 + 16 字节 tag。
- SenderApproval（7）、ReceiverApproval（8）：各 65 字节原批准签名记录。
- Ticket（6）：12 字节 nonce + 1..4096 字节原 AEAD 明文对应 ciphertext + 16 字节 tag；
  信封长度限定为 29..4124 字节，验证头部后才分配有界缓冲。
- CapabilityOffer（16）、CapabilityReply（17）：各 67 字节原签名能力记录。

除受限 Ticket 信封外，按当前期望阶段读取精确固定长度头及栈数组；
拒绝错误顺序、magic、Kind 或长度，不按对端长度选择解析器。
发送方先验签接收方批准再密封 Ticket，接收方打开实际 Ticket 并核对根身份。
发送方持有自己原始能力 offer；接收方验签并绑定该记录生成 reply。
双方明确同意后，原 negotiated 签名绑定与原 socket 归入按值消费的测试状态。
接收方已发送 reply 不意味着发送方已接受。发送方边界检查仅观察本地
状态、可见对端关闭或意外数据，不能证明远端 Registry 存活。

本轮不发送恢复 request/grant，未分配生产帧号或新签名用途，
不改变 [72](72-e132d-authenticated-capability-binding.md) 的固定向量。
不接入生产控制服务、provider 槽、Worker、真实 Core 恢复或 Registry 单次许可。

## 3. 生命周期与验收边界

每个测试端点取得原连接租约；实际 PAKE 期间持有 KSF 租约并在认证完成后释放。
之后仍保有原连接租约，直至真实 Wire 所有者 Drop 并关闭 socket。
Wire 在真实读写中检查单调期限、停止标志和 socket 错误；候选不续期。
测试验证：

- 真实能力交换后原连接租约仍存在，发送方撤销后也不提前归还；
  Drop 后发送端归零，对端观察关闭后其租约仍保留到 Drop。
- 任一方不允许恢复均无 negotiated 状态，双方连接计数归零。
- 仅发送错误顺序或超大长度头，不发送 body，即被拒绝。
- 篡改签名 reply 拒绝，不产生发送方状态。
- 部分 reply 与紧缩绝对期限，调用 authenticated 不恢复旧期限。
- 本地关闭及实际对端断开均失败关闭，租约最终归零。
- invitation feature 下实际 TM1 导入及真实 Ticket 经原 TCP AEAD 交付，
  根身份核对成功后才交换能力记录；无远端 GET，最终取消实际发送句柄。

这里的 30 秒单调期限及实验 offer 时间属于测试夹具，
不是生产 profile 的真实墙钟/Registry 生命周期。
没有验证真实邀请准入、资源竞争下的 provider 槽释放和 Worker 结算；
未证明两个端点同时收到对方的最终状态或提供生产网络恢复权限。
后续先绑定真实 Registry 会话所有权、绝对期限、撤销及 provider/Worker
结算，再审查一次性 grant 和真实 Core 证据消费。
不进入 E13.2-E，不创建 Tag 或 Release。

## 4. 本地验收与候选门禁

Linux Sprite 锁定依赖离线验证：core-transfer 全目标 145 passed、
0 failed、1 existing ignored；无默认 feature 全目标 110 passed、0 failed、0 ignored。
新增七项（其中一项依赖 invitation feature）均通过相应配置。
两种配置严格 Clippy、根及两个独立 workspace Rustfmt、234 文件规模门禁、
CI 策略、发行版本、原三组 Python/Rust 固定向量 12/12 和 diff 检查通过。
初次专项编译缺少 Sealed 导入，补齐后完整重测。
core-transfer 编译及 Clippy 工具连接中断，回读实际完成日志确认通过。
在独立工作树准备后续代码，PR #82 合并后核对远端 main 与原候选 Git Tree 一致，
切换至实际合并提交，不引入并行主线变化。
候选使用同仓库 ci/full- 分支，全量常规 20 和 PAKE 4；
PR #82 独立 main 及本候选适用验收全部通过后才允许 Rebase。
变更文档 179 个相对链接、双语 ToDo 15/15 一致性检查通过。


## 5. 独立主线验收

PR #83 已完成 Rebase 合并，main 提交
`78827f2da9d26bbf9c6dad16045b0f5d3b7e48b8`，
Git Tree `f11f59979be87ac932a9350df5cdf838d6f47cd3` 与通过验收的候选一致。
候选 20/20、PAKE 4/4；独立 main
[常规 8/8](https://github.com/bruceblink/sendmer/actions/runs/49312574743)、
[PAKE 1/1](https://github.com/bruceblink/sendmer/actions/runs/49312574887)。
实际三平台 stable 及独立 PAKE 日志确认七项 live_control 测试和原恢复边界。
下一候选：[74](74-e132d-registry-control-ownership.md)。
