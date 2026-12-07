# A13.1 局域网发现适配器评估

状态：适配器评估。本文定义发现路径、数据字段、权限和验收条件，不实现 multicast、HTTP
注册或 sendmer Core 新 API。
日期：2026-12-08。

## 术语和职责

| 中文名称 | English / 标识 | 负责组件 | 边界 |
| --- | --- | --- | --- |
| 发现适配器 | Discovery Adapter | AlterSendmer | 发现候选设备和连接端点 |
| 公告 | Announcement | Discovery Adapter | UDP multicast 上的公开候选信息 |
| 注册回退 | HTTP Register Fallback | Discovery Adapter | multicast 失败后的单播注册请求 |
| 手工地址 | Manual Address | 用户界面 | 用户主动输入的控制端点 |
| 邀请信封 | Invitation Envelope | E13.1 Invitation Adapter | 绑定邀请、临时指纹和过期时间 |
| 核心传输 | sendmer Core | sendmer Core | 只处理已确认 Ticket 和现有接收流程 |

发现适配器不保存 Ticket、不决定用户信任、不解析文件内容、不管理缓存。用户确认和 PAKE
由 E13.1 Invitation Adapter 负责，Core 继续负责 Ticket、传输、事件、恢复和原子导出。

## 1. 评估范围

发现适配器需要评估以下路径。

1. IPv4 UDP multicast announcement。
2. 已知局域网地址上的 HTTP register 请求。
3. 用户输入控制地址或扫描 QR。
4. 用户继续使用现有 Ticket 入口。

LocalSend v2.2 使用 multicast announcement 和 HTTP register 回退。sendmer 适配器可以借鉴
路径顺序，但公告字段、设备指纹和 Ticket 保护仍使用 E13.1 的独立规则。

## 2. 公告字段

### 2.1 公开字段

```json
{
  "schema_version": 1,
  "invitation_id": "b8a6e2d4-3f6b-4d84-b7d8-2c7b9f5a1e30",
  "expires_at_ms": 1790000000000,
  "sender_label": "Office Mac",
  "device_fingerprint": "9c4e7a12d4c3",
  "protocol": "sendmer-invite-v1",
  "control_port": 53318
}
```

公告只携带公开字段。它不携带 Ticket、短口令、`qr_secret`、PAKE 秘密、文件名、文件摘要、
私钥或长期设备标识。公告总长度上限为 2 KiB，字段类型、长度和 `schema_version` 在入口检查。

### 2.2 设备标识

`device_fingerprint` 是本次邀请临时公钥的截短展示值。它用于列表去重和用户选择，不直接
授予连接权限。完整指纹和 PAKE transcript 只在 E13.1 核对页面使用。

`sender_label` 只用于界面展示，最大 32 个 Unicode 标量值。适配器不能使用标签作为稳定设备
ID，也不能把 LocalSend 的 fingerprint 直接写入 sendmer 长期设备身份。

## 3. 发现路径

### 3.1 Multicast

- 启动和刷新时发送有限次数的公告，不持续高频广播。
- 每个网络接口独立处理 IPv4 multicast，失败时记录稳定错误类别。
- 接收端拒绝超长、未知 schema、过期、字段类型错误和自发公告。
- 同一 `invitation_id` 和指纹的重复公告合并，更新端点和过期时间。
- 发现结果进入待核对列表，不自动启动 PAKE 或 Core receive。

IPv6 multicast 可以作为后续扩展。IPv6 链路本地地址需要接口范围信息，未完成平台矩阵前不
进入默认构建。

### 3.2 HTTP 注册回退

multicast 不可用时，适配器可以向用户提供的局域网地址发送 register 请求。请求和响应使用
相同的公开字段、长度限制和过期规则。HTTP 回退不能绕过用户确认，也不能在响应中携带完整
Ticket。

请求失败、证书错误、地址不属于允许范围或响应字段异常时，适配器显示稳定错误类别，并保留
手工地址和现有 Ticket 入口。网络错误文本不进入用户文案和诊断摘要。

### 3.3 手工地址和 QR

手工地址和 QR 用于发现权限受限、跨网段或 multicast 被过滤的环境。QR 可以携带控制端点、
公开 PAKE offer 和一次性 `qr_secret`，但不携带完整 Ticket。

QR 和手工地址都必须进入 E13.1 的指纹核对、双方确认、过期和单次使用流程。发现适配器不
把扫描成功当作接收同意。

## 4. 平台权限和用户提示

| 平台 | 主要权限或限制 | 用户提示 | 回退 |
| --- | --- | --- | --- |
| Windows | 防火墙、网络配置、网卡接口 | 说明本地网络发现用途和端口 | 手工地址、QR、已有 Ticket |
| macOS | Local Network privacy、签名和 Info.plist | 说明将发现附近设备并显示系统授权结果 | 手工地址、QR、已有 Ticket |
| Linux | 防火墙、桌面 portal、接口差异 | 说明发现失败原因和可用路径 | 手工地址、QR、已有 Ticket |
| Android | Local network、厂商网络策略和前后台限制 | 只在用户主动进入发现页面时启动 | QR、手工地址、已有 Ticket |
| iOS/iPadOS | Local Network permission、multicast 能力和沙盒 | 在系统权限说明中解释发现用途 | QR、手工地址、已有 Ticket |

拒绝本地网络权限时，页面显示权限状态和系统设置入口。适配器不循环请求权限，不把权限
拒绝写成发送失败，不在后台静默启动发现。

## 5. 信任和隐私边界

- 发现数据只作为候选连接信息，不能替代 E13.1 的设备指纹核对。
- 公告不包含完整 Ticket、短口令、文件名、内容摘要、私钥和长期设备身份。
- 发现列表中的标签和短指纹可以被附近攻击者伪造，确认页必须显示完整指纹和剩余时间。
- 诊断只记录阶段、稳定错误码、公告数量、候选数量和耗时，不记录地址列表、Ticket 或密钥。
- 发现结果只在当前运行会话内保存，除非用户主动将设备加入历史。
- 历史摘要不保存完整网络地址和邀请密钥，过期邀请自动移除。

## 6. 失败和恢复

| 事件 | 适配器状态 | 用户动作 |
| --- | --- | --- |
| multicast 被拒绝 | `discovery_unavailable` | 手工地址、QR 或已有 Ticket |
| HTTP 注册失败 | `registration_failed` | 检查地址、权限或切换回退 |
| 公告过期 | `expired_invitation` | 重新发现或请求新邀请 |
| 指纹不匹配 | `fingerprint_mismatch` | 停止确认，返回列表 |
| PAKE 失败 | `pake_failed` | 按限制重试，超过限制撤销邀请 |
| 发送方关闭 | `sender_unavailable` | 使用已有 Ticket 或重新创建邀请 |
| Core 可恢复失败 | 现有 Core 错误码 | 使用当前已认证 Ticket 重试 |

发现适配器重启后清除候选设备和邀请临时状态。Core 的持久接收缓存仍按现有规则工作，但恢复
需要有效 Ticket 和可重新连接的发送方。

## 7. 验收条件

- 两台设备在同一 IPv4 局域网内完成发现、列表去重、指纹核对、确认和回退。
- multicast 被禁用或权限拒绝时，HTTP、手工地址和 QR 路径给出明确结果。
- 公告超长、未知 schema、过期、重复、自发和字段错误均安全丢弃。
- 发现过程不输出 Ticket、短口令、完整地址列表、文件名或私钥。
- 指纹不匹配、重复邀请、用户拒绝、发送方关闭和 Core 可恢复失败都有对应状态。
- Windows、macOS、Linux、Android、iOS/iPadOS 的权限提示和回退流程完成平台测试。
- 真实窗口操作日志经过脱敏，发现适配器不改变 sendmer Core 默认行为。

E13.1 独立安全评审和 AlterSendmer 真实窗口验收通过后，才允许建立发现适配器代码模块。
实现首批只覆盖 IPv4 multicast、HTTP 回退、手工地址和 QR，不承诺 IPv6 或完整 LocalSend
transfer 互通。

## 8. 参考资料

- [LocalSend Protocol v2.2](https://github.com/localsend/protocol/blob/main/README.md)
- [LocalSend platform compatibility](https://github.com/localsend/localsend/blob/main/README.md)
- [Apple TN3179 Local Network privacy](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy)
- [Android background tasks](https://developer.android.com/develop/background-work/background-tasks)
