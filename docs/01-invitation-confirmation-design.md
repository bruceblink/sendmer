# E13.1 邀请与接收确认设计

状态：设计草案。本文冻结设计边界、数据字段和交互要求。普通设计/代码审查确认密码方案、
参数与测试证据前不进入默认构建。2026-12-08 起 sendmer 与 RoamSend 独立开发；
本文的客户端交互描述为下游契约，不要求在 sendmer 的测试模型切片中实现客户端 UI。

## 术语表与命名规则

| 中文名称 | English / 缩写 | 职责 | 不包含的职责 |
| --- | --- | --- | --- |
| 邀请 | Invitation | 绑定一次发送会话、发送方临时身份、用途和过期时间 | 账号、长期授权、历史记录 |
| 传输票据 | Ticket | 由 sendmer Core 生成并交给接收流程使用的 bearer capability | 设备身份、用户账号、长期分享链接 |
| 邀请信封 | Invitation Envelope | 通过发现、手工地址或 QR 传递的公开连接信息 | 完整 Ticket、私钥、文件名、文件内容 |
| 短口令 | Short Code | 用户输入或扫描的 PAKE 秘密 | Ticket 的替代物、设备长期密码 |
| PAKE 会话 | PAKE Session | 使用短口令完成双方密钥协商和密钥确认 | 文件传输、缓存恢复、账号登录 |
| 设备指纹 | Device Fingerprint | 标识本次邀请的临时公钥，供用户核对 | 永久设备身份、授权凭据 |
| 接收确认 | Receive Confirmation | 接收方确认发送方身份和内容摘要后启动 receive | 修改 sendmer Core 的下载和导出规则 |

固定字段使用 `snake_case`。时间字段使用 Unix epoch 毫秒。二进制字段使用无填充 Base64url。
指纹使用小写十六进制 SHA-256。协议版本使用独立的 `schema_version`，不复用 crate 版本。
设备指纹输入固定为 `SHA-256(UTF-8("sendmer/invitation-fingerprint/v1") || invitation_id 的 16
字节 || sender_ephemeral_public_key)`。列表显示前 12 个十六进制字符，详情页显示完整 64 个
字符。指纹使用本次邀请的临时公钥，不表示长期设备身份。
固定向量位于 `tests/fixtures/invitation_fingerprint_vector_v1.json`，校验脚本会验证 UUID 字节序、
Base64url 解码和 SHA-256 结果。

## 1. 目标和范围

本阶段为 AlterSendmer 设计附近设备邀请、短口令、QR 和接收确认流程。sendmer Core 继续提供
Ticket、内容校验、恢复、原子导出和结构化事件。适配器负责发现、用户界面、PAKE 会话和
确认结果的编排。

本阶段的设计出口包含以下内容。

- 明确攻击者能力、保护对象、信任边界和失败处理。
- 冻结邀请生命周期、过期规则、重放处理和用户确认顺序。
- 定义不携带完整 Ticket 的发现信封、手工输入数据和 QR 数据。
- 给出 PAKE 绑定字段、加密 Ticket 载荷和最小文件摘要。
- 给出发现失败回退、错误码、脱敏日志和下游 UI 交互原型。

本阶段不新增 Core 公开 API，不改变现有 Ticket 格式，不实现 multicast、HTTP 注册或移动端
后台服务。Core 的现有 `receive(ticket, options)` 是邀请完成后的唯一接收入口。
2026-12-08：PAKE 短口令邀请和直接 Ticket 二维码是两条独立入口。直接二维码包含原始 bearer
Ticket，不提供受保护邀请的身份、口令或双确认语义。PAKE 保留为正式开发方向，候选实现与
验证见 [07-invitation-pake-prototype.md](07-invitation-pake-prototype.md)。PAKE 本身不提供
网络定位，远端 rendezvous 需另行设计。

## 2. 威胁模型

### 2.1 攻击者能力

攻击者可以监听、复制、延迟、丢弃或修改同一局域网内的 UDP、HTTP 和 QR 图像。攻击者可以
重复提交邀请数据、伪造设备名称、尝试错误口令和观察公开错误类别。攻击者可以控制一个局域网
地址，并向发现端口发送超大或格式错误的数据。

攻击者不能直接读取发送方或接收方进程的内存，不能替换受信任的应用二进制，不能控制用户主动
核对设备指纹后的确认动作。端点被完全攻陷、用户主动分享 Ticket、操作系统密钥环被读取和
发送方已经泄露的文件内容均超出本设计范围。

### 2.2 保护对象和信任边界

| 对象 | 保护要求 | 负责组件 |
| --- | --- | --- |
| Ticket | 发现数据和日志中不出现明文，PAKE 成功后才传递给接收流程 | AlterSendmer adapter |
| 短口令 | 不进入日志、历史、剪贴板诊断和 URL 查询参数 | UI 和 PAKE adapter |
| 临时设备身份 | 与邀请绑定，用户可核对，过期后失效 | AlterSendmer adapter |
| 文件摘要 | 在接收确认前只提供数量、总字节数和根类型 | sender adapter |
| 文件内容 | 继续由 sendmer Core 的 Ticket、BLAKE3、manifest 和原子导出保护 | sendmer Core |

发现网络、邀请适配器、PAKE 会话和 sendmer Core 之间存在明确边界。发现网络只提供候选连接信息。
PAKE 会话只提供密钥确认和加密控制载荷。Core 只接收已经确认的 Ticket 和现有 `ReceiveOptions`。

### 2.3 安全目标

- 被动监听者无法从发现信封、手工地址或 QR 中恢复 Ticket。
- 修改邀请字段会导致 PAKE 上下文或设备指纹校验失败。
- 旧邀请在过期、使用、撤销或发送方关闭后不能重新启动接收。
- 接收方在调用 Core 前看到发送方临时指纹和最小内容摘要，并完成主动确认。
- 发送方可以看到接收设备的临时指纹，并在交付 Ticket 前拒绝未预期的接收方。
- 失败路径不回显短口令、Ticket、绝对路径、文件名或底层连接标识。

## 3. 邀请生命周期

邀请默认有效期为 10 分钟，适配器允许的最大有效期为 30 分钟。一次性 Ticket 交付授权
原子地进入 `accepted`，从此禁止再次接受和新认证；结束可重试会话后进入 `used`。发送方关闭、用户撤销、PAKE 失败次数达到限制或过期检查失败时进入 `expired` 或
`revoked`。适配器重启后清除内存中的邀请状态，旧邀请需要重新创建。
`issued_at_ms` 和 `expires_at_ms` 只用于显示和跨进程传递。发送方以创建时的单调时钟截止时间
执行最终检查，接收方允许最多 60 秒的时钟偏差完成协商。超过发送方截止时间的请求始终拒绝。

| 状态 | 可执行动作 | 终止条件 |
| --- | --- | --- |
| `created` | 生成临时密钥、指纹、短口令和公开信封 | 显示给用户后进入 `published` |
| `published` | 接收发现、手工地址或 QR 连接 | 过期、撤销、PAKE 失败次数超限 |
| `authenticated` | 双方查看临时指纹和最小内容摘要并请求确认 | 指纹不匹配、任一用户拒绝、会话超时 |
| `accepted` | 一次性交付授权；仅同一会话可在可重试失败或取消后重试 | 完成、永久失败、撤销或重试资格过期 |
| `used` | 只允许查看本次结果 | 永久终止 |
| `expired` | 返回过期错误，不启动 Core | 永久终止 |
| `revoked` | 返回撤销错误，不启动 Core | 永久终止 |

候选生命周期契约：每个邀请同时最多存在一个待完成认证尝试。滚动 60 秒最多准入 5 次
认证尝试（成功与失败均占用准入额度）；达到 20 次累计认证失败立即撤销。
窗口边界到达 60 秒时释放对应旧额度，拒绝或繁忙的准入不启动新的认证。
最终密码方案与防滥用参数仍需普通设计/代码审查确认。
PAKE、Ticket 解密、指纹比较和有效期检查都在发送方与接收方执行。发送方是邀请状态的唯一
运行时记录，接收方只保存当前交互所需的短期状态。
邀请进入 `accepted` 后禁止新的 PAKE 会话。当前已认证的接收会话可以在发送方有效期内使用
内存中的 Ticket 再次调用 Core，以支持 Core 的可重试失败、取消和持久缓存恢复。新的设备或
新的接收会话必须创建新邀请。

## 4. 邀请信封

### 4.1 发现信封

multicast 和 HTTP 注册只发送公开字段。信封不包含 Ticket、短口令、PAKE 秘密、文件名、文件
摘要、私钥或长期设备标识。

```json
{
  "schema_version": 1,
  "invitation_id": "b8a6e2d4-3f6b-4d84-b7d8-2c7b9f5a1e30",
  "expires_at_ms": 1790000000000,
  "sender_label": "Office Mac",
  "device_fingerprint": "9c4e7a12d4c3f7a9b5e4c1d2f0a8b7c6e5d4c3b2a1908f7e6d5c4b3a29181716",
  "protocol": "sendmer-invite-v1",
  "control_port": 53318
}
```

`invitation_id` 使用随机 UUIDv4 的规范字符串。`sender_label` 最多 32 个 Unicode 标量值，
只用于列表展示。`control_port` 只表示邀请适配器的连接端口，不能推导 Ticket。发现消息必须
限制为 2 KiB。超出限制或字段类型错误时丢弃，并记录稳定错误类别。

### 4.2 QR 和手工地址数据

受保护邀请的 QR 数据包含公开协商配置和控制端点。QR 中的 `qr_secret` 是一次性
高熵随机值。每次认证必须生成新的 SPAKE2 share；公开 offer 不得携带供重复认证使用的
固定 share。直接 Ticket 二维码不属于本节受保护邀请格式。手工输入模式不发送 `qr_secret`，接收方输入六个固定词表中的单词作为短口令。
两种模式都必须绑定同一个 `invitation_id`、用途和临时公钥。

```json
{
  "schema_version": 1,
  "invitation_id": "b8a6e2d4-3f6b-4d84-b7d8-2c7b9f5a1e30",
  "expires_at_ms": 1790000000000,
  "sender_label": "Office Mac",
  "device_fingerprint": "9c4e7a12d4c3f7a9b5e4c1d2f0a8b7c6e5d4c3b2a1908f7e6d5c4b3a29181716",
  "control_endpoints": ["https://192.0.2.10:53318"],
  "pake_offer": "U0VORE1FUi1QQUtFLU9GRkVS",
  "secret_mode": "qr",
  "qr_secret": "Y3Jvc3Mtc2Vzc2lvbi1xci1zZWNyZXQ"
}
```

手工短口令使用固定词表 `eff_large_v1` 中的六个单词。生成器使用操作系统安全随机源，用户
界面按三个词一组显示，输入时允许空格和连字符，规范化后再进入 PAKE。词表版本、单词数量和
规范化规则进入 PAKE 上下文。短口令不写入 URL、剪贴板历史、诊断文件或事件载荷。
QR 信封最多 8 KiB，`pake_offer` 最多 4 KiB，控制端点最多 4 个，每个端点长度最多 255 个
字节。超过限制时停止解析，不根据外部长度分配无界内存。

### 4.3 加密 Ticket 载荷

PAKE 双方使用用途字符串 `sendmer/invitation/v1`、`invitation_id`、双方临时公钥、规范化
信封和 PAKE transcript 派生会话密钥。双方完成密钥确认后，发送方使用 AEAD 加密以下载荷。
`pake_offer` 包含发送方临时身份公钥和 PAKE 协议版本；PAKE 的随机 share 在每次协商中生成。
接收方临时身份公钥在 PAKE 首次消息中提供，
两把临时公钥都进入 transcript 和指纹计算。

```json
{
  "schema_version": 1,
  "invitation_id": "b8a6e2d4-3f6b-4d84-b7d8-2c7b9f5a1e30",
  "root_kind": "directory",
  "file_count": 12,
  "total_size_bytes": 1048576,
  "content_hash": "696629d7b9e50215bf202da7e15c1558ba7b890aef43137eefa21312db681b71",
  "ticket": "ZW5jcnlwdGVkLXNlbmRtZXItdGlja2V0"
}
```

发送方先发送去除 `ticket` 的摘要。接收方确认设备指纹、根类型、文件数量、总字节数和内容
摘要后，发送方再发送加密 Ticket 载荷。接收方将 Ticket 交给现有 Core receive 流程，Core
继续负责 manifest、路径安全、BLAKE3、缓存恢复和原子导出。

PAKE 实现必须使用经过安全评审的标准实现。设计阶段不复制 croc 的自定义密码库，不在
sendmer Core 中手写 PAKE、密钥派生或 AEAD。实现评审需要固定算法、参数、随机源、密钥擦除
和互操作测试向量。

## 5. 交互流程

```mermaid
sequenceDiagram
    participant S as 发送方 UI
    participant SA as 发送方邀请适配器
    participant D as 局域网发现或 QR
    participant RA as 接收方邀请适配器
    participant R as 接收方 UI
    participant C as sendmer Core

    S->>SA: 创建发送会话
    SA->>C: 请求现有 send 入口并取得 Ticket
    SA->>SA: 生成 invitation_id、临时密钥、指纹和过期时间
    SA-->>D: 发布公开邀请信封
    D-->>RA: 返回候选设备和控制端点
    R->>RA: 核对设备标签、短指纹并输入短口令或扫描 QR
    RA->>SA: 发起 PAKE 并绑定用途和 invitation_id
    SA-->>RA: 完成密钥确认并发送加密摘要
    RA-->>R: 显示根类型、文件数量、总字节数和内容摘要
    RA-->>S: 显示接收设备临时指纹和请求状态
    S->>SA: 确认允许该接收设备
    R->>RA: 主动确认接收内容
    RA->>SA: 请求一次性加密 Ticket
    SA-->>RA: 发送加密 Ticket
    RA->>C: 调用现有 receive(ticket, options)
    C-->>R: 发送进度、终态和结构化错误
    SA->>SA: 标记邀请已用并清除短期秘密
```

接收方在指纹匹配和内容摘要确认前不调用 Core。PAKE 完成后，发送方 UI 显示接收设备的临时
指纹和请求状态。发送方用户确认后，接收方再确认内容摘要。发送方在交付 Ticket 前检查邀请
仍为 `authenticated`，并将邀请原子地标记为 `accepted`。重复请求返回 `invitation_used`。
Core 返回可重试失败时，接收方继续使用当前已认证会话中的 Ticket。该行为不重新打开邀请，
也不增加新的 PAKE 尝试。

## 6. 发现回退

发现路径按以下顺序尝试。

1. UDP multicast announcement，适合同一局域网内的自动发现。
2. 对已知局域网地址执行 HTTP 注册请求，适合 multicast 被系统或网络设备过滤的情况。
3. 手工输入控制地址或扫描 QR，适合发现权限受限或跨网段场景。
4. 用户继续使用现有 Ticket 入口，适合所有邀请路径不可用的情况。

每条回退路径都使用相同的邀请信封和 PAKE 绑定规则。回退不会降低短口令、过期、指纹和
一次性使用要求。发现失败只展示稳定错误类别和下一条可用路径，不展示网络堆栈或内部地址列表。

## 7. 错误码和用户文案

| 错误码 | English | 简体中文 | 处理 |
| --- | --- | --- | --- |
| `invalid_invitation` | Invitation is invalid | 邀请数据无效 | 丢弃信封，允许重新发现 |
| `expired_invitation` | Invitation has expired | 邀请已过期 | 要求发送方创建新邀请 |
| `invitation_used` | Invitation was already used | 邀请已使用 | 不重试当前邀请 |
| `fingerprint_mismatch` | Device fingerprint does not match | 设备指纹不匹配 | 停止确认流程 |
| `pake_failed` | Verification failed | 验证失败 | 增加失败次数，不回显口令 |
| `user_rejected` | Receive was rejected | 用户拒绝接收 | 清除短期会话 |
| `sender_unavailable` | Sender is unavailable | 发送方不可用 | 提供手工地址或现有 Ticket 入口 |
| `ticket_invalid` | Transfer ticket is invalid | 传输票据无效 | 不调用重试以外的发现路径 |

错误码进入适配器诊断时只携带 `invitation_id` 的截短摘要、阶段、耗时和失败次数。日志不携带
短口令、QR 原文、Ticket、文件名、绝对路径、私钥或底层连接标识。

## 8. 设计审查与验收条件

进入生产实现前必须完成以下检查。允许先编写独立的测试模型与测试向量，
不接入网络或公开 API。取消独立自动安全审查不等于取消密码方案的技术检查。

- PAKE 算法、参数、密钥派生上下文、AEAD nonce 和随机源由普通设计/代码审查确认。
- 公开信封、QR 数据和加密 Ticket 载荷各有正向、过期、字段篡改和超长输入样例。
- 重放、并发接受、重复 QR、错误口令、指纹修改和发送方关闭均有状态机测试。
- 发送方确认和接收方确认均有拒绝测试，复制 QR 的请求不能绕过发送方确认。
- 指纹计算、信封规范化、60 秒时钟偏差、2 KiB/8 KiB 长度限制和 `eff_large_v1` 词表有固定测试向量。
- 发现失败时可以切换到手工地址和现有 Ticket，回退路径不改变安全规则。
- English 和简体中文错误文案固定，其他 locale 通过完整性检查。
- 交互原型覆盖发送方发布、接收方核对、内容确认、拒绝、过期、重复邀请和恢复失败。
- 本机真实进程和适用平台 CI 覆盖拒绝确认、过期、重复邀请和故障回退；日志经过脱敏。
  两台实体设备和物理网络切换作为延期的非阻塞验收，客户端真实窗口另行验收。

协议样例和指纹向量保存在 `tests/fixtures/invitation_*_v1.json`。样例字段、脱敏边界和长度限制使用
`python3 tests/validate-invitation-design.py` 检查。该脚本验证设计样例，不代表 Core 已经实现
邀请协议。

密码方案及必要的运行时证据未经普通设计/代码审查确认前不新增 Core API，
不把发现结果当作可信设备，不把短口令作为长期授权，不进入默认构建。
测试专用生命周期契约见 `tests/invitation_lifecycle.rs`；它只验证合成身份和认证结果下的
状态转换，不提供真实 PAKE 或 Ticket，不证明网络重放防护、密钥清除或运行时授权安全。

## 9. 参考资料

- [LocalSend Protocol v2.2](https://github.com/localsend/protocol/blob/main/README.md)
- [LocalSend 项目与 CLI](https://github.com/localsend/localsend#command-line-interface)
- [croc README](https://github.com/schollz/croc)
- [croc Web PAKE 与邀请说明](https://github.com/schollz/croc/blob/main/web/README.md)
