# E13.1 邀请安全内部预审

状态：内部预审记录。本文整理设计证据和残余风险，不能替代实际密码方案与实现验证。
2026-12-08 起不再要求独立自动安全审查，密码设计检查并入普通设计/代码审查。
日期：2026-12-08。

## 术语和审查边界

| 名称 | English / 缩写 | 本次审查职责 | 排除范围 |
| --- | --- | --- | --- |
| 邀请适配器 | Invitation Adapter | 管理发现、PAKE、确认和短期 Ticket 交付 | sendmer Core 传输实现 |
| 设计信封 | Invitation Envelope | 公开传递连接字段和临时指纹 | 完整 Ticket 和文件内容 |
| PAKE 会话 | PAKE Session | 建立会话密钥并完成双方确认 | 选择未经评审的密码实现 |
| Core 接收流程 | Core Receive | 使用已经确认的 Ticket 下载和导出 | 发现、用户界面和设备列表 |

审查对象是 [`01-invitation-confirmation-design.md`](01-invitation-confirmation-design.md)、
三个 JSON 样例和对应的自动化检查。审查不把设计样例当作运行时实现证据。

## 证据索引

| 编号 | 证据 | 作用 |
| --- | --- | --- |
| E13.1-D1 | `docs/01-invitation-confirmation-design.md` | 威胁模型、状态机、字段、交互和回退路径 |
| E13.1-D2 | `tests/fixtures/invitation_*_v1.json` | discovery、QR、Ticket 载荷和设备指纹样例 |
| E13.1-T1 | `tests/validate-invitation-design.py` | JSON、长度和脱敏边界检查 |
| E13.1-T2 | `tests/invitation_design.rs` | Cargo 测试入口和字段边界检查 |

## 威胁与控制审查

| 风险 | 设计控制 | 当前证据 | 状态 |
| --- | --- | --- | --- |
| 发现数据泄露 Ticket | discovery 和 QR 不携带 Ticket，Ticket 通过加密载荷交付 | E13.1-D1、D2、T1、T2 | 设计覆盖，待适配器实现 |
| 邀请重放 | UUIDv4、10 分钟默认期限、单次使用、发送方状态检查 | E13.1-D1、T1、T2 | 设计覆盖，待状态机测试 |
| 局域网中间人 | 临时公钥指纹、PAKE transcript 绑定、双方确认 | E13.1-D1、D2、T1 | PAKE 参数和实现待普通设计/代码审查 |
| 复制 QR 后抢先接收 | 发送方查看接收设备临时指纹并确认后交付 Ticket | E13.1-D1 | 交互测试待完成 |
| 短口令猜测 | 固定六词口令、PAKE、5 次/60 秒和 20 次累计失败限制 | E13.1-D1 | 参数待密码方案评审 |
| 超大输入消耗资源 | discovery 2 KiB、QR 8 KiB、PAKE offer 4 KiB、端点数量和长度上限 | E13.1-D2、T1、T2 | 样例边界已验证 |
| 日志泄露隐私 | 禁止记录口令、QR、Ticket、路径、文件名和连接标识 | E13.1-D1 | 适配器脱敏测试待完成 |
| 时钟偏差绕过过期 | 发送方使用单调截止时间，接收方只允许 60 秒协商偏差 | E13.1-D1 | 实现和边界测试待完成 |
| 协议降级 | `schema_version`、用途字符串和 PAKE 版本进入上下文 | E13.1-D1 | PAKE 版本策略待冻结 |
| Core 重试扩大邀请权限 | `accepted` 后禁止新 PAKE，当前会话只复用内存 Ticket | E13.1-D1 | Core 适配测试待完成 |

## 已确认的设计决定

- 发现信封不包含完整 Ticket、短口令、文件名、文件内容和长期设备标识。
- 设备指纹使用本次邀请的临时公钥，列表显示截短值，详情显示完整值。
- 发送方和接收方都必须确认，发送方确认位于 Ticket 交付之前。
- Invitation Adapter 负责邀请状态和用户确认。Core 只接收已确认的 Ticket。
- 现有直接 Ticket 入口继续作为发现失败时的回退路径。
- 密码方案和运行时证据未经普通设计/代码审查确认前不新增 Core 公开 API，不进入默认构建，不实现 multicast 或 HTTP 注册。

## 残余风险

### PAKE 算法和参数

设计只规定用途、上下文绑定和双方确认。具体 PAKE、椭圆曲线或群参数、密钥派生、AEAD nonce、
随机源和密钥清除策略仍未冻结。生产实现前必须由普通设计/代码审查确认，
并提供跨实现测试向量。当前候选原型见
[07-invitation-pake-prototype.md](07-invitation-pake-prototype.md)，已执行 RFC 9382
P-256 标准向量及真实双向确认、错误口令和加密载荷回归。独立包只验证合成身份、口令和
载荷的密码学操作，尚无独立密码实现间互通、实际身份所有权证明或真实 Ticket 交付证据。
固定上下文、Argon2id 资源参数及库选择仍是候选；生产前须确认全局准入与资源上限。
后续测试通道使用预固定 Ed25519 公钥、每次新随机尝试及严格有界帧验证实际持有证明，
见 [08-invitation-pake-control-prototype.md](08-invitation-pake-control-prototype.md)。
不将预固定公钥当作网络信任建立，不将 Ready 签名当作真实用户确认；
后续隔离模型将实际 PAKE 控制通道与共享生命周期、双方签名批准及一次性交付许可结合，
见 [09-invitation-pake-authorization-prototype.md](09-invitation-pake-authorization-prototype.md)。
受控本地策略、预知摘要和合成载荷不等同于真实用户确认、真实邀请发现、跨连接资源治理或
实际 Ticket 接收；这些生产验证仍待完成。

### 用户确认质量

设备指纹可以防止协议字段被静默替换，但用户仍可能忽略指纹或确认错误设备。UI 必须把发送方
和接收方指纹、过期时间、文件数量和总字节数放在同一确认界面，并提供拒绝路径。

### 运行时状态一致性

`accepted` 的原子转换、并发请求、进程崩溃和 Core 可重试失败需要在适配器实现中测试。设计样例
不能证明运行时锁、内存清除或跨进程行为。

### 跨平台网络能力

multicast、HTTP 注册、HTTPS 证书处理和系统网络权限还没有在真实 Windows、macOS 和 Linux
设备上验证。发现失败时必须保留手工地址和现有 Ticket 回退。

## 进入实现前的验收条件

以下条件用于生产邀请适配器实现及验收。可先建立不接入生产的状态模型和测试向量。

1. 普通设计/代码审查确认 PAKE 算法、参数、上下文、随机源、AEAD 和密钥清除策略。
2. 生成并回读 discovery、QR、PAKE 和加密 Ticket 的正向、篡改、过期、重放和超长测试向量。
3. 适配器状态机测试覆盖并发接受、双方拒绝、复制 QR、发送方关闭、Core 重试和过期。
4. 下游 UI 原型、真实窗口及本地化由独立客户端项目负责，不阻塞 sendmer 测试模型。
5. 本机真实进程和适用 CI 验证发现、手工地址、QR、拒绝、过期与回退；日志经过脱敏。
   实体双设备测试延期，不记为通过，不阻塞当前 sendmer 开发切片。

## 已执行检查

```text
python3 tests/validate-invitation-design.py
cargo test --locked --all-features --test invitation_design
cargo clippy --locked --all-features --test invitation_design -- -D warnings
```

以上命令只验证设计样例和边界。新增 `tests/invitation_lifecycle.rs` 的合成状态模型已通过
12 项本地测试；它不能证明 PAKE 实现、真实身份绑定、设备发现或 UI 行为已经完成。
