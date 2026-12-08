# E13.1 真实 Ticket 受保护交付验收

日期：2026-12-08。状态：PR #25 已合并；独立 TM1 精确配额修复候选通过本机验收，远端 CI 待核验。

## 1. 实现边界

基于 PR #24 的 SMI2 隔离控制通道与共享生命周期模型，将实验帧升级为 SMI3。
独立、不发行的 tests/pake-prototype 包通过 path dev-dependency 引用现有 sendmer 库，
启用 manifest 和 persistent-recovery；根 Cargo.toml、Cargo.lock、生产代码及公开 API 不变。
PAKE、确定性测试工具和新增依赖不进入正式 crate 的正常依赖图。
隔离锁文件以主线 Core 锁为基础，保留已验证的 PAKE 版本，并将无关生成器/Windows 依赖
恢复到根项目已有的 Rust 1.91 兼容版本；其他平台实际工具链验收仍以 CI 为准。

父进程创建固定 131,085 字节的临时普通文件，不获取、传递或记录真实 Ticket。
发送子进程通过已有 send_handle 生成并持有 SendHandle，只有密码学认证通过才启动分享。
使用 relay disabled 和 IPv4 回环；以实际 handle 的根 hash、根类型和 payload 字节构造摘要。
文件数固定为 1，且发送方验证该文件为预期合成 fixture，不允许任意用户文件。
真实 Ticket 只在发送方一次性 accept 后取出、加密并通过控制通道交付。
接收方核对已批准摘要的 root hash 与真实 BlobTicket，使用现有
receive_with_limits_and_cancellation，接收端限额严格为 1 文件、131,085 payload 字节。
接收成功后校验最终文件逐字节一致、输出目录无额外暂存项、持久缓存 v1 目录为空。
确认回执之前保持发送 handle 存活；成功关闭，异常取消。不把关闭返回值解释为独立
测量了所有物理存储资源。不声称已有实际用户界面、网络发现或远程口令定位。

## 2. SMI3 候选控制帧

原 9 字节头、4124 字节 body 硬上限、版本及顺序校验保留。新增 Summary(9) 和 Receipt(10)。
Summary 在 Ready 后、SenderApproval 前交付，12 字节随机 nonce、非空且至多 512 字节
明文的 AES-128-GCM 密文及 16 字节标签。HKDF 从同一已确认 Ke 使用独立的
sendmer/invitation-summary-key/v1 加 NUL 域派生摘要密钥；Ticket 使用原 ticket-key 域。
两种密钥各自一次性消费，完整上下文仍为 AAD。摘要密文不能作为 Ticket 密文使用。
真实摘要固定 50 字节：schema=1、根类型=1、8 字节大端文件数、8 字节大端 payload 字节、
32 字节根 hash。合成模式仍使用既有摘要 fixture。此处不是冻结生产摘要格式。
双方批准签名绑定实际收到并验证的摘要字节，而非仅预先知道的摘要。

接收方完成载荷解密及验证（真实模式还须 Core receive、内容与缓存检查）后，发送
64 字节 Ed25519 Receipt。用途 6，绑定完整上下文、摘要 SHA-256、两份实际批准帧
和完整加密 Envelope SHA-256。发送方必须验证回执才返回成功；丢失或修改回执使
本次交付终止，不重新开启授权。回执仅是接收方受控测试代码的结果声明，
不是对任意恶意客户端实际保存文件的远程证明。真实 UI 确认仍以可信本地模拟决定代替。

## 3. 本机实测与限制

Linux x86_64、Rust 1.99.1：完整专项 31 项通过、0 失败、2 ignored。
ignored 分别为由矩阵显式启动的子进程入口，以及新增的 TM1 精确限额成功预期复现。
不将 TM1 标记为通过，也不跳过任何此前已有测试。合成控制矩阵覆盖 26 场景；
真实 legacy 矩阵覆盖 8 场景：正常交付、错误口令、双方分别拒绝、摘要篡改、Ticket 密文
篡改、真实 Ticket 与获准摘要 hash 不匹配、完成回执篡改。
正常与回执篡改场景验证真实输出和缓存清理；回执篡改只允许接收方成功，发送方拒绝。
其他 6 个负例均确认无最终文件、未创建接收缓存，故不启动真实 Core receive。
真实矩阵三轮 24/24 场景通过，日志 SHA-256：
f35e7436ba9e3ccb4ceaf4339f904a1e28d89c39789e4c2a1a982b07ee4b090b。
最终专项全量及根项目回归见 PR 实际验收记录。原生 CI 待验证。

## 4. 历史 TM1 精确配额缺口与独立修复

实际 TM1 单文件在相同 1 文件、131,085 payload 字节配额下稳定失败；
真实结构化错误为 RemoteRejected / Metadata，发送方没有成功回执。
复现 SHA-256：1ea531dd277e8c8bd91b66c1b43bd1ff51b79c62abc6f8b896835a961cf33082。
直接原因的源码证据：src/core/receiver/context.rs 的 DownloadPlan 在集合大小阶段
把首个 Collection metadata 之外的所有 child 算成 payload；src/core/receiver/retry.rs
在解读 TM1 之前执行这个计划的资源限制，而 TM1 sender 将保留 manifest 作为一个 child。
这是初步配额计算与最终 TM1 语义不一致的问题。不能通过增加任意文件或字节配额修复。
需要独立 Core 修复：先验证集合元数据所绑定的 TM1 保留项及有界大小，再准确计算
普通文件与 payload 配额，保持实际下载、缓存恢复和最终 manifest 验证的安全上限。
覆盖精确边界、超过限额、伪造/重复保留项、畸形 manifest、legacy 与无 manifest feature。

```bash
cargo test --locked --manifest-path tests/pake-prototype/Cargo.toml --test exchange -- --nocapture
cargo test --locked --manifest-path tests/pake-prototype/Cargo.toml --test exchange control::live_ticket_handoff_through_existing_core -- --exact --nocapture
cargo test --locked --manifest-path tests/pake-prototype/Cargo.toml --test exchange control::live_tm1_exact_payload_quota -- --exact --nocapture
```

原 PR #25 的最后一条曾通过 `--ignored` 显式复现缺陷（实际 exit 101）。独立 Core 修复候选
保留正向断言并移除该 ignored 标记，本机真实 TM1 单文件传输已按原配额通过，专项 32 项通过，
仅子进程入口 ignored。新增目录及超限拒绝、恶意映射和持久缓存跨进程恢复验证；详细实现边界与日志
见 [主线计划](MAINLINE.md)。原生 CI 仍需核验，此切片不宣称完整 E13.1 验收完成。

## 5. 后续

先修复 TM1 精确配额并完成真实文件、目录和恢复验收；同时收敛 Windows MSVC 恢复范围
测试的额外初始请求观测问题，保留精确范围与载荷断言。之后再推进生产邀请适配器、
全局准入、可信身份来源、操作确认和短口令 CLI。直接 Ticket 二维码保持独立。
不修改 RoamSend，不创建发行标签。
