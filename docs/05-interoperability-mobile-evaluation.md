# I13.1 互通与移动端评估

状态：平台能力和维护成本评估。本文不实现 LocalSend 协议、移动端后台服务或新的 Core API。
日期：2026-12-08。

## 术语和职责

| 中文名称 | English / 标识 | 职责 | 边界 |
| --- | --- | --- | --- |
| LocalSend 适配器 | LocalSend Adapter | 解析 LocalSend discovery 和 transfer 数据 | 不修改 sendmer Core 的 Ticket 和缓存 |
| 移动端适配器 | Mobile Adapter | 管理移动平台权限、前后台生命周期和用户界面 | 不把后台限制隐藏为传输成功 |
| 互通 | Interoperability | 与 LocalSend 设备或协议交换数据 | 不代表两个协议天然共享 Ticket |
| 平台能力矩阵 | Platform Capability Matrix | 记录网络、权限、后台、打包和测试条件 | 不替代真实设备验收 |

## 1. 评估范围

本阶段评估以下问题。

- LocalSend v2.2 的发现、指纹和 REST 传输是否适合独立适配器。
- Android、iOS、iPadOS、macOS、Windows 和 Linux 的局域网权限与后台执行条件。
- 移动端是否可以在用户确认后稳定完成一次 send 或 receive。
- 互通和移动端维护是否会扩大 sendmer Core 的协议、缓存和发布范围。

sendmer Core 继续只处理 Ticket、iroh 传输、manifest、缓存、事件和原子导出。LocalSend 互通
需要独立适配器和独立安全评审。移动端适配器负责平台权限、前后台生命周期、文件选择器、QR
和用户确认。

## 2. LocalSend 互通分析

### 2.1 协议事实

LocalSend Protocol v2.2 定义了 UDP multicast announcement、HTTP 注册回退、设备标签、版本、
设备类型、端口、协议和 fingerprint 字段。HTTPS 模式使用证书 SHA-256 作为 fingerprint，
HTTP 模式使用随机 fingerprint。协议默认使用 `224.0.0.167` 和端口 `53317`，但实现可以配置
地址和端口。

LocalSend 的 discovery 能力适合作为独立的候选设备列表来源。它的 fingerprint 和 sendmer
E13.1 临时指纹含义不同，适配器不能把 LocalSend fingerprint 直接当作 sendmer Ticket 的信任
证明。用户确认、PAKE 和 sendmer Ticket 保护仍需要独立执行。

### 2.2 互通路径

| 路径 | 可行性 | 需要的适配器工作 | 安全边界 |
| --- | --- | --- | --- |
| 只读取 LocalSend discovery | 高 | 解析 announcement、HTTP register、过期和去重 | 结果只作为候选设备，继续使用 E13.1 确认 |
| sendmer 发送到 LocalSend | 低到中 | 实现 LocalSend upload、session、checksum 和错误映射 | 不能使用 sendmer Ticket 代替 LocalSend 会话 |
| LocalSend 发送到 sendmer | 低到中 | 实现 LocalSend receive/download API 和路径映射 | 需要独立路径安全、权限和完整性评审 |
| 两边共享现有 Ticket | 不成立 | 需要两端都实现 sendmer Ticket 和 iroh | LocalSend 原生客户端不会解析 sendmer Ticket |
| QR 只交换 sendmer 邀请 | 中 | LocalSend 设备列表只用于发现，实际连接使用 E13.1 | 仍需 PAKE、双方确认和 Ticket 交付 |

当前建议只评估 discovery 和 QR 引导。完整 LocalSend transfer 互通需要独立协议转换层、
完整性检查、路径安全和错误映射，不进入默认构建。

## 3. 平台能力矩阵

| 平台 | 局域网权限 | 后台传输条件 | 文件选择和导出 | 主要维护成本 | 当前结论 |
| --- | --- | --- | --- | --- | --- |
| Windows | 防火墙、网络配置和用户确认 | 桌面进程可以持续运行，系统休眠和防火墙仍需测试 | 原生文件选择器和 no-replace 语义可复用 | 网络权限、签名、两种 Rust 目标 | 适合先做桌面适配器 |
| macOS | macOS 15 起受 Local Network privacy 控制 | 桌面进程可持续运行，权限与签名关联 | 文件选择器和现有 Core 导出可复用 | Info.plist、签名、权限重置和 notarization | 适合桌面适配器，需真实权限测试 |
| Linux | 防火墙、桌面 portal 和发行版差异 | 桌面进程可持续运行，桌面环境可关闭应用 | portal 和文件权限差异明显 | 发行版、portal、打包和 multicast | 先支持手工地址和 QR |
| Android | 局域网访问和设备网络状态由系统及厂商控制 | 长任务通常需要用户可见的 foreground service，restricted 状态可能阻止后台任务 | Storage Access Framework 和媒体权限需要原生适配 | API 级别、厂商限制、通知、前台服务 | 先做用户在前台的一次传输 |
| iOS/iPadOS | iOS 14 起需要 Local Network permission，multicast 还需要对应能力和配置 | 应用生命周期和后台执行限制更严格，持续传输需要原生后台方案和真实测试 | document picker、文件提供者和沙盒路径需要原生适配 | 权限文案、entitlement、签名、后台恢复 | 先做前台传输和 QR 回退 |
| Fire OS | Android 分支的权限和厂商行为需要单独确认 | 继承 Android 约束并增加设备差异 | 复用 Android 选择器需要设备测试 | 商店、系统版本和后台策略 | 暂不承诺 |

Android 官方文档说明，后台进程可能被系统限制，长期或用户可见的任务通常需要 foreground
service 和通知。受限应用可能不能启动或继续 foreground service、作业和告警。iOS 和 iPadOS
的 Local Network privacy 从 iOS 14 开始由用户控制，应用需要 `NSLocalNetworkUsageDescription`，
multicast 场景还需要对应网络能力。macOS 15 起也受 Local Network privacy 影响。

## 4. 身份确认差异

LocalSend 的 fingerprint 用于发现、避免自发现和 HTTPS 证书确认。sendmer E13.1 的设备指纹
绑定一次邀请的临时公钥，并通过 PAKE transcript、发送方确认和接收方确认保护 Ticket 交付。

适配器必须保留以下字段的分离。

- LocalSend `fingerprint` 只标识发现候选设备。
- sendmer `device_fingerprint` 只标识当前邀请临时身份。
- sendmer Ticket 只在 E13.1 双方确认后交给 Core。
- LocalSend 的设备标签、端口和协议字段不能替代用户确认。

如果适配器把 LocalSend HTTPS 证书 fingerprint 映射到 sendmer 临时指纹，必须在 UI 中同时显示
两者的来源和用途。适配器不能把证书 pinning 结果写入 sendmer 长期设备身份。

## 5. 后台和恢复边界

移动端传输必须按用户主动操作启动。应用进入后台、系统暂停进程、用户撤销权限或系统回收进程
时，适配器需要保存 Core 可恢复所需的缓存位置和会话摘要，并在应用恢复后重新连接。Ticket
仍然需要满足现有有效期和发送方在线要求。

移动端不能把系统允许的后台时间写成 sendmer 的可靠性保证。前台服务、通知、后台任务、文件
提供者和系统休眠行为都需要按平台记录实测结果。失败时向用户显示可恢复状态和手工 QR/Ticket
回退，不把进程被系统暂停写成传输完成。

## 6. 维护成本评估

| 工作项 | 预计影响 | 需要的独立证据 |
| --- | --- | --- |
| LocalSend discovery | 中 | v2.2 字段、IPv4/IPv6、过期、权限和 malformed packet 测试 |
| LocalSend full transfer | 高 | upload/download/session/checksum/路径安全和互通设备矩阵 |
| Android 前台传输 | 高 | API 级别、通知、foreground service、restricted 状态和进程重启 |
| iOS 前台传输 | 高 | Local Network permission、multicast entitlement、document picker 和恢复 |
| 移动端后台恢复 | 很高 | 两个平台的系统回收、休眠、网络切换和缓存恢复 |
| 发布和签名 | 高 | 应用商店、桌面签名、权限说明、隐私文案和更新流程 |

只实现 discovery 和 QR 引导时，sendmer Core 继续复用现有能力，维护范围集中在适配器和权限。
完整互通或移动端后台传输会引入新的协议状态、平台生命周期和发布要求，需单独立项。

## 7. 建议的后续顺序

1. 完成 E13.1 独立安全评审和 AlterSendmer 真实窗口验收。
2. 在桌面端先实现 LocalSend discovery 只读适配器，发现结果通过 E13.1 邀请确认后连接。
3. 用手工地址和 QR 作为 multicast 失败回退，并记录权限拒绝和过期结果。
4. 在 Android 和 iOS 上先验收前台单次传输，不承诺后台持续传输。
5. 只有在真实设备矩阵通过后，才评估 LocalSend full transfer 或移动端后台恢复。

## 8. 参考资料

- [LocalSend Protocol v2.2](https://github.com/localsend/protocol/blob/main/README.md)
- [LocalSend 平台兼容性](https://github.com/localsend/localsend/blob/main/README.md)
- [Apple TN3179 Local Network privacy](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy)
- [Apple NSLocalNetworkUsageDescription](https://developer.apple.com/documentation/BundleResources/Information-Property-List/NSLocalNetworkUsageDescription)
- [Android background tasks](https://developer.android.com/develop/background-work/background-tasks)
- [Android background optimization](https://developer.android.com/topic/performance/background-optimization)
