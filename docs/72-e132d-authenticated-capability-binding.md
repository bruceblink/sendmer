# E13.2-D：认证会话与目录恢复能力绑定测试原型

状态：测试专用原型已通过全量候选 CI 并合并，独立 main 验收尚未完成（2026-12-14，第 5 节）。生产目录网络恢复仍禁用。
基线 main：`51e32fd642a9f0ab803194c772d878dd8fb77a0c`，
Git Tree：`fe020641b0b7e9f951fb175b0946f3c6abc02f84`。
[独立 bootstrap](71-e132d-recovery-bootstrap-profile.md) ·
[能力记录](70-e132d-directory-resume-capability.md) ·
[原会话授权](69-e132d-directory-resume-authorization.md) ·
[Core 恢复证据](67-e132d-directory-core-recovery-evidence.md)。

## 1. 范围

复用实际 loopback TCP 上的候选 profile PAKE 双向 MAC、签名 share 与 Ready 验证。
保留双方原 attempt、实际 PAKE transcript 和确认后的 AEAD 状态，不从网络自报字段
重建或替换认证结果。候选选择 schema 3 和 SMI4，仍不是生产协议分配。
测试 fixture 使用实际监听端口，但测试墙钟与 per-I/O timeout 不代表生产期限/预算。

TCP 握手结束后，测试在本地按值组合双方状态，并不通过 TCP 发送后续目录批准、
Ticket、能力记录或 grant。使用原 AEAD 加密/打开 99 字节摘要，校验接收方配额，
验证双方原身份签名批准，密封并打开原 Ticket，校验根身份。
无默认 feature 测试使用明确的合成根载荷；invitation feature 测试使用真实 TM1 Core
导入目录和实际 Ticket，通过现有 ticket_root_hash 解析根身份，并取消实际发送句柄。
不执行远端 GET、实际恢复、生产 Registry 准入或 provider 槽结算。

## 2. 候选状态与签名

按值消费认证后的交付状态，发送方只能保留自己生成的能力 offer，
接收方先验签原 offer，再生成绑定该记录的 reply。发送方验签原 reply，
且双方显式 opt-in 后才形成独立 NegotiatedBinding。
任一方拒绝恢复不产生该状态；目录批准拒绝、根不一致、跨会话记录、
错误签名均失败关闭。测试状态只能消费一次以产生 request/grant 或验证结果；
这不是 Registry 原子许可，不能替代真实 provider 结算、会话期限与撤销检查。

新的签名用途域为 ASCII `sendmer/invitation-directory-resume-negotiated/v1` + NUL。
消息按顺序精确拼接：

- 新用途域、1 字节用途（request=1，grant=2）。
- 5 字节候选 bootstrap profile（00 03 00 01 01）。
- 原 473 字节目录 request 签名输入，绑定 Context、完整 99 字节摘要、
  双方批准、原 Ticket 信封摘要、固定序号；不拼接旧签名。
- 两条原始 67 字节能力记录（offer 在前、reply 在后），不重新编码。
- grant 额外绑定已经验证的原 64 字节 request 签名。

request 为 663 字节、grant 为 727 字节；Ed25519 签名直接覆盖完整输入，
分别用原接收方、原发送方密钥生成和严格验证。
保持 [68](68-e132d-directory-resume-signature-design.md) 和 [70](70-e132d-directory-resume-capability.md)
的旧向量与用途隔离；新固定向量由独立 Python struct/hashlib/cryptography 交叉验证。
离线重复验签不等于重放防护。只有原认证交付对象能够产生测试状态，
原型内部低层签名函数不是生产权限接口。

## 3. 实际验证与剩余边界

测试覆盖实际 TCP PAKE 后四种双方 opt-in 组合、任一目录批准拒绝、错误 Ticket 根、
不同 attempt 的能力和 grant、篡改 reply/grant、旧用途签名互拒、
错误身份/版本/记录绑定、固定签名向量，以及 invitation feature 下实际 TM1 Ticket。
保持已发行单文件恢复、原目录禁用、生产 profile、帧、依赖、feature 和默认配置不变。

后续必须把候选记录与真实控制连接的阶段、原 Registry 期限/撤销/所有权绑定；
确认实际原 provider 槽释放及 Worker 严格结算后，才允许原 Registry 单次 grant。
接收方必须按值消费真实 Core 失败证据、重新取得独占租约并复验缺失范围。
未完成这些门禁前不得启用生产目录恢复，不进入 E13.2-E，不创建 Tag 或 Release。

## 4. 本地验收与候选门禁

Linux Sprite 锁定依赖离线验证：core-transfer 全目标 138 passed、0 failed、
1 existing ignored；无默认 feature 全目标 104 passed、0 failed、0 ignored。
新增 8 项（其中 1 项依赖 invitation feature）均通过相应配置。
两种配置严格 Clippy 通过。独立 Python 与 Rust 三组固定向量 4/4 + 4/4 + 4/4。
实际 TCP 认证与真实 TM1 Ticket 组合测试均通过，但后续能力记录仅本地传递。
Core 组合编译期间工具连接中断，回读实际进程与完整日志确认完成并通过。
根及两个独立 workspace Rustfmt、231 文件规模门禁、CI 策略、发行版本与 diff 检查通过。
共享邀请测试变更使用同仓库 ci/full- 候选，全量常规 20 和 PAKE 4；
实际跨平台日志及审查通过后 Rebase，独立日常 main 8+1 验收。
变更文档 172 个相对链接、双语 ToDo 15/15 一致性检查通过。

## 5. 合并及独立主线验收记录（2026-12-14）

[PR #82](https://github.com/bruceblink/sendmer/pull/82) 精确候选 head
`44677d13de0fc4c5c8e71216c15a69e01af17b73`，
[全量常规 20/20](https://github.com/bruceblink/sendmer/actions/runs/49280307088)、
[全量 PAKE 4/4](https://github.com/bruceblink/sendmer/actions/runs/49280307089)。
实际五平台 Stable 及四个 PAKE 作业日志已核对；八项新增测试、目录禁用、
原单文件签名恢复回归通过，无未解决审查问题。
Rebase 后 main `426b8d1b656e149e2b6695a617b076a72b33ff27` 的 Git Tree
`055afa6f16593d6fe9b18996f76df2cc7a41811f` 与测试候选完全一致，合并分支已不存在。
本轮记录时，[独立常规](https://github.com/bruceblink/sendmer/actions/runs/49283151253)
7/8 已成功，macOS ARM64 Stable 尚排队；
[独立 PAKE 1/1](https://github.com/bruceblink/sendmer/actions/runs/49283151299) 已成功。
Linux GNU、Windows MSVC 与独立适配器实际日志已核对。
完整独立主线验收仍待 macOS 作业及日志核实，不能以候选通过替代。
下一候选：[73](73-e132d-live-control-lifecycle.md)，其合并门禁包含上述待验收项。
