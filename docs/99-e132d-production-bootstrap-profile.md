# E13.2-D：生产启动 profile 与控制帧兼容设计

## 术语与状态

- `Offer` 是邀请发布方签名身份、邀请期限、控制端口和协议配置的固定编码。
- profile 是 `Offer` 中五字节的 schema、密码套件和短口令配置。
- `SMI3` 是当前已发行单文件邀请使用的生产控制帧标识。`SMI5` 是本设计冻结的目录专用新 profile 帧标识。
- `Context` 是 PAKE 和签名证明绑定的会话数据，包含双方身份、尝试 ID、期限和 `Offer` 摘要。
- “固定向量”指由独立 Python 标准编码、SHA-256 与 Ed25519 库计算的字节和摘要，再由 Rust 测试逐项核对。

本文件冻结目录专用生产 profile 和控制帧编码，作为后续实现及互通验收依据。第二项已完成本地验收：独立 Python 与 Rust 固定向量、兼容拒绝测试、邀请 workspace、PAKE 原型和 Windows MSVC 根 workspace 检查均通过。该验收不表示生产入口已开放。本切片包括本设计及 test-only Offer、帧头和签名固定向量；不增加 SMI5 生产 listener、CLI、Registry 恢复授权或目录恢复入口。本切片未核验远端 CI；跨平台生产接入证据留待后续真实安全接入切片。

## 1. Profile 与兼容边界

目录 profile 的五字节字段固定为 `00 04 00 01 01`。字段分别表示 schema 4、P-256 suite 1 和 short-code mode 1。该 profile 使用四字节 magic `SMI5`。候选 schema 3 与 `SMI4` 继续仅用于历史测试原型，不分配为生产协议。

Legacy `SMI3` 保持 schema 2、P-256 suite 1 和 short-code mode 1。它的 `Offer` 字节、旧 `Context`、PAKE 输入、签名用途和既有帧不变。两种 profile 使用各自完整 `Offer` 字节生成 SHA-256，并把该摘要放入既有 `Context` 字段。v1 fingerprint 继续只绑定 invitation ID 和发送方公钥，因此不能代替本地 profile 选择。

接收端必须从可信本地输入明确选择 profile 和完整 pin，再验证网络 `Offer`。发送端仅接受与本地发布 profile 相同的完整 `Offer` 摘要。未知、缺失、错配、截断或篡改的 profile、magic、Kind 和长度均关闭当前连接并拒绝，不做自动降级、重认证或重新协商。需要旧端互通时，用户必须另发 Legacy 邀请。

| 接收端本地选择 | 收到的 Offer 与帧 | 处理 |
| --- | --- | --- |
| Legacy | `SMI3` magic 与预期 Kind/长度 | 按现有生产流程处理 |
| Legacy | `SMI5` 帧头 | 在读取 body 前按 `Frame` 拒绝，不降级 |
| Legacy | `SMI3` Kind 13，body 含 schema 4 | 读取固定 128 字节 Offer，再按 profile 不匹配拒绝；不进入 PAKE 或申请 KSF |
| 目录 profile | `SMI5` Kind 13，body 含 schema 4 | 读取固定 Offer 并进入本设计定义的严格阶段序列 |
| 目录 profile | `SMI5` Kind 13，body 含 schema 2、schema 3 或未知 profile | 读取固定 Offer 后拒绝；不回退 |
| 目录 profile | `SMI3` 帧头 | 在读取 body 前按 `Frame` 拒绝 |
| 任一 profile | 未知 Kind、错误阶段、长度、截断、重复或乱序帧 | 拒绝并结束连接 |

## 2. SMI5 帧编码

每帧头固定九字节，依次为四字节 ASCII `SMI5`、一字节 Kind、四字节无符号大端 body 长度。解析器由当前阶段选择唯一预期 Kind 和长度。固定 body 使用栈上定长数组。变长 body 只有 Kind 6 可用，接收端先检查长度范围，再分配内存。任何解析错误都不得继续解释同一连接上的后续字节。

| Kind | 名称 | body 长度 | 规则 |
| --- | --- | ---: | --- |
| 1 | ReceiverShare | 129 | 固定 |
| 2 | SenderShare | 129 | 固定 |
| 3 | ReceiverMac | 32 | 固定 |
| 4 | SenderMac | 32 | 固定 |
| 5 | Ready | 64 | 固定 |
| 6 | TicketEnvelope | 29–4124 | 12 字节 nonce、至少 17 字节密文，至多 4112 字节密文 |
| 7 | SenderApproval | 65 | 固定 |
| 8 | ReceiverApproval | 65 | 固定 |
| 9–12 | 未分配 | 拒绝 | 此 profile 保留编号，SMI5 不接受 |
| 13 | Offer | 128 | 固定 schema 4 编码 |
| 14 | Hello | 80 | 固定 |
| 15 | DirectorySummary | 127 | 12 字节 nonce、99 字节摘要、16 字节 AEAD tag |
| 16 | CapabilityOffer | 67 | 3 字节记录头、64 字节 Ed25519 签名 |
| 17 | CapabilityReply | 67 | 3 字节记录头、64 字节 Ed25519 签名 |
| 18 | DirectoryResumeRequest | 64 | 固定 Ed25519 签名 |
| 19 | DirectoryResumeGrant | 64 | 固定 Ed25519 签名 |
| 20 | DirectoryReceipt | 64 | 固定 Ed25519 签名 |

Kind 9–12 在 SMI5 中明确保留并拒绝，不为目录 profile 赋予别的含义。Kind 18/19 只在双方能力记录验证通过且出现合格 Core 失败后进入恢复分支时允许。Kind 20 是普通交付和恢复交付都需要的最终收据。帧号本身不构成许可。

## 3. 严格阶段顺序

正常目录交付与目录恢复共用以下会话初始化和批准顺序：

1. `13 Offer`，发布方发送固定 schema 4 Offer。
2. `14 Hello`，接收方发送 attempt ID、接收方公钥和完整 Offer 摘要，共 80 字节。
3. `1 ReceiverShare`。
4. `2 SenderShare`。
5. `3 ReceiverMac`。
6. `4 SenderMac`。
7. `5 Ready`。
8. `15 DirectorySummary`。
9. `7 SenderApproval`。
10. `8 ReceiverApproval`。
11. `6 TicketEnvelope`。
12. Kind 16 `CapabilityOffer`。
13. Kind 17 `CapabilityReply`。

Kind 16 和 17 的记录均绑定已验证的 schema 4 Offer、原 Context、完整目录摘要、双方批准和已验证 Ticket envelope 摘要。接收端先验证发送方记录，再签署 reply。发送方保留原 offer 并验证 reply。任何一方 opt-out 时走普通目录交付路径，不创建恢复许可。双方 opt-in 只表示恢复可用，不会触发恢复请求。

如果首次 Core 传输成功，双方无论是否 opt-in 都以 Kind 20 `DirectoryReceipt` 结束普通交付。只有实际 Core 返回符合既有资格条件的可重试失败，接收端才发送 Kind 18 `DirectoryResumeRequest`。发送端需按原会话、原 Worker/provider 资源结算、期限与撤销状态检查后，由 Registry 单次发放许可，再发送 Kind 19 `DirectoryResumeGrant`。恢复传输成功后接收端发送 Kind 20 `DirectoryReceipt`。

拒绝或无效的 grant 使原会话终止，不能再进入成功收据路径。EOF 或传输中断按现有 `Closed` 语义结束。完整但错误的帧头按 `Frame` 拒绝。能力记录和帧序列不能单独创建 Core 凭证、许可或授权。

## 4. 固定签名用途和字段绑定

schema 4 使用现有 `Context` 二进制布局与域 `sendmer/invitation-context/v1\0`，长度为 171 字节。布局为 domain、schema `0001`、P-256 suite `0001`、short-code mode `01`、16 字节 invitation ID、16 字节 attempt ID、8 字节大端 expires_at_ms、32 字节 receiver ID、32 字节 sender ID 和 32 字节 SHA-256 `Offer` digest。schema 4 已在 `Offer` 摘要中绑定认证尝试。目录 bootstrap 的 SPAKE2、身份签名 share、确认 MAC、Ready 和 AEAD 继续使用现有标准库及固定实现。没有通过本设计重新实现密码算法。

目录批准继续使用已有用途 4/5 和原 Context。Ticket envelope 与目录摘要也继续使用现有 AEAD 和绑定。旧目录恢复签名用途保持隔离，schema 4 使用新的 v2 域：

- 能力用途域为 `sendmer/invitation-directory-resume-capability/v2\0`。发送方 offer 消息依次拼接域、角色 `01`、五字节 profile `0004000101`、原 473 字节目录恢复 v1 request 签名消息、三字节记录头 `0001 01`。接收方 reply 消息依次拼接相同域、角色 `02`、profile、相同 473 字节 request 消息、记录头和完整 67 字节发送方 offer。记录头为两字节大端 capability 记录版本 1 和一字节意愿 0 或 1。两端 Ed25519 签名分别为 67 字节记录中的后 64 字节。
- negotiated request/grant 用途域为 `sendmer/invitation-directory-resume-negotiated/v2\0`。request 消息依次拼接域、用途 `01`、profile、原 473 字节 request 消息、完整 67 字节 capability offer 和 67 字节 capability reply。接收方用原 receiver identity 签名。grant 消息依次拼接域、用途 `02`、上述相同字段和完整 64 字节 request 签名。发送方用原 sender identity 签名。消息长度分别为 663 和 727 字节。
- 普通目录交付及恢复后的收据保持原用途 6、原目录 receipt 字节绑定和 64 字节签名。它不加入新的 profile 字段，因为其原 Context 已通过 Offer digest 绑定 schema 4，且能力记录和恢复授权必须由既有状态分别验证。旧 request/grant v1 不得通过 v2 验证，v2 签名也不得通过 v1 验证。

签名覆盖完整字节串，不签消息摘要。SHA-256 消息摘要仅用于独立测试向量比对。所有身份签名使用现有 `ed25519-dalek` 严格验证，PAKE、AEAD 与散列继续使用仓库已锁定依赖。

## 5. 固定向量与验收

独立脚本 `tests/pake-prototype/production-bootstrap-vectors.py` 使用 Python `struct`、`hashlib` 和 `cryptography` 生成向量。Offer/Context 固定输入包含 invitation ID `000102030405460788090a0b0c0d0e0f`、attempt ID `101112131415461798191a1b1c1d1e1f`、expires_at_ms `0x0102030405060708`、端口 `0xD02E`、发送方 seed `22` 重复 32 字节、接收方 seed `11` 重复 32 字节、已有 short-code profile。端口按网络字节序编码为 `d0 2e`。测试公钥和私钥 seed 仅用于可复现向量，不用于生产。

脚本和 Rust 专项核对完整 128 字节 Offer、Offer digest、保持 v1 定义的 fingerprint、由该 schema 4 Offer 构造的完整 171 字节 Context 及摘要、17 个 SMI5 九字节帧头，以及能力 v2 和 negotiated v2 签名输入摘要与完整签名。签名向量使用固定目录摘要、原批准 transcript、固定 Ticket envelope、该 schema 4 Context、profile 和能力记录。两种实现都用同一个 schema 4 Context 重建原 directory-resume v1 的 473 字节请求消息格式，再将其字节作为 v2 transcript 的字段；这不是复用旧版 Context 的向量。两种实现必须从输入独立重建向量，不互相读取生成文件。

本项固定向量验收覆盖：schema 2 固定向量及 SMI3 行为不变；生产 SMI3 对端收到 SMI5 magic 后在读取 body 前拒绝；SMI5 对端收到 SMI3 magic 后在读取 body 前拒绝；SMI3 Kind 13 的完整 Offer 若携带 schema 4，则在解析 Offer 后、PAKE/KSF 前拒绝；SMI5 Kind 13 的 schema 2、schema 3 和未知 profile 也在 Offer 解析后拒绝；未知 Kind、Kind 9–12、错误长度、边界外 Envelope、错误顺序、重复、截断头和截断 body 均拒绝；能力及 request/grant v1/v2 的跨 profile 和跨用途签名验证失败；普通 receipt 仍按原用途验证。Rust 专项还逐帧读取冻结的普通与恢复阶段序列。这里的 Rust/Python 测试不运行真实 Registry、Worker、Provider 或 Core 恢复路径。后续真实会话验收仍需证明失败时 Registry 不发放许可、许可一次消费、Worker/provider 结算和恢复后的收据处理。

设计与向量检查命令如下：

```powershell
python tests/pake-prototype/production-bootstrap-vectors.py
cargo +stable fmt --all -- --check
cargo +stable test --locked --all-features --bin sendmer production_profile_
cargo +stable test --locked --all-features --bin sendmer schema4_
cargo +stable check --locked --workspace --all-features --bins --tests --examples
cargo +stable clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo +stable test --locked --workspace --all-features --bins --tests --examples
```

`production_profile_` 过滤器匹配 7 项 Offer/Context 与 SMI5 帧测试。`schema4_` 过滤器匹配 3 项 v2 签名用途测试；两组共 10 项专项测试。SMI3 对 SMI4/SMI5 的拒绝及 schema 4 Offer 拒绝由根包全量测试覆盖。共享邀请源码由根包 `sendmer` 二进制测试编译，不是根库测试。Python 命令独立重建字节、摘要和 Ed25519 签名。根 workspace check、strict Clippy 和全量 tests 按 [03 工程验收、合并与发布](plan/03-quality-and-release.md) 执行。根据该计划，代码切片直接在 `main` 审查并提交；当切片退出条件要求跨平台证据时，在准确的 `main` SHA 上触发并核对指定作业。固定向量不证明 Registry、Worker/provider 结算、跨进程 Core 恢复或生产互通完成。

### 本地验收结果

- Windows Rust stable 1.100.1，host 为 `x86_64-pc-windows-msvc`。根 workspace 的 fmt、全功能 check、strict Clippy、构建和全量测试均通过；全量测试为 579 passed、0 failed、12 ignored。`production_profile_` 七项和 `schema4_` 三项专项测试均通过；`invitation_design` 补验为 1 passed、0 failed、0 ignored。根全量测试也覆盖 SMI3 对 SMI4/SMI5 的拒绝及 schema 4 Offer 拒绝。
- 根包 `production_profile_` 与 `schema4_` 专项过滤测试通过。独立 invitation workspace 默认配置为 129 passed、0 failed、0 ignored；`core-transfer` 为 173 passed、4 ignored；`cli-candidate` 库为 173 passed、4 ignored，CLI 单测 7 passed，集成测试 3 passed。三种配置的 all-target check、test、strict Clippy 和 fmt 均通过。
- 独立 PAKE 原型为 83 passed、2 ignored，fmt 和 strict Clippy 通过。Python 脚本核对 17 个 SMI5 帧头及 Offer、Context、capability 和 negotiated v2 签名向量。代码规模检查覆盖 257 个文件并通过。
- 以上是本机证据。本切片未核验远端 CI。后续真实生产接入切片再按 03 号计划要求收集适用的跨平台证据。

## 6. 实施边界与回退

本设计冻结 schema 4、`SMI5` 和以上目录控制帧编码，后续实现必须严格遵守。当前切片新增设计记录及 test-only 独立 Python/Rust 固定向量和帧兼容检查，不新增 SMI5 生产解析器、监听器、CLI、Registry 授权或 Core 恢复路径。Legacy `SMI3` 行为与已发行单文件用途域保持不变。

下一项是可信本地 profile 选择与 Registry 绑定。后续代码需分别实现并验收双方真实认证与 capability exchange、生产帧读写、Registry 单次授权、原 Worker/provider 资源结算和真实 Core 恢复。若本设计需要撤销，仅撤销 99 号文档和对应的 test-only 向量/检查改动，不回退此前合并的 Legacy 行为。

[返回主线索引](MAINLINE.md)
