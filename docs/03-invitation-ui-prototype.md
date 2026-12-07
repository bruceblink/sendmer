# E13.1 邀请与接收确认 UI 原型

状态：低保真交互原型。本文供 AlterSendmer 实现和安全评审使用，不改变 sendmer Core API。
日期：2026-12-08。

## 术语和职责

| 中文名称 | English / 标识 | 负责组件 | 交互边界 |
| --- | --- | --- | --- |
| 发送方界面 | Sender UI | AlterSendmer | 创建邀请、展示代码、确认接收设备 |
| 接收方界面 | Receiver UI | AlterSendmer | 选择设备、核对指纹、确认内容 |
| 邀请适配器 | Invitation Adapter | AlterSendmer | 维护 PAKE、邀请状态和短期 Ticket |
| 核心接收流程 | Core Receive | sendmer Core | 使用 Ticket 下载、恢复和原子导出 |
| 短指纹 | Short Fingerprint | 两端界面 | 列表中显示前 12 个十六进制字符 |
| 完整指纹 | Full Fingerprint | 详情和确认界面 | 显示 64 个十六进制字符供核对 |

所有新文案同时提供 English 和简体中文。Ticket、短口令、QR 原文、绝对路径和底层连接标识
不进入页面标题、历史记录、诊断导出或无障碍树的隐藏字段。

## 1. 发送方发布邀请

### 1.1 创建页面

| 元素 | English | 简体中文 | 规则 |
| --- | --- | --- | --- |
| 页面标题 | Send nearby | 附近发送 | 页面进入后聚焦标题或第一个可操作元素 |
| 选择内容 | Choose files or folder | 选择文件或文件夹 | 复用现有文件选择器 |
| 有效期 | Invitation expires in 10 minutes | 邀请将在 10 分钟后过期 | 默认 10 分钟，最大 30 分钟 |
| 创建按钮 | Create invitation | 创建邀请 | 内容为空或有效期无效时禁用 |
| 取消按钮 | Cancel | 取消 | 关闭发送流程并清除临时状态 |

创建页面不显示 Ticket。文件路径只在本地选择器和发送方确认页面使用，不复制到邀请信封。

### 1.2 发布页面

创建成功后显示以下区域。

```text
Send nearby
附近发送

Invitation expires in 09:42
邀请将在 09:42 后过期

Short code
短口令
[ alpha river   cedar stone ]

Scan to connect
扫描连接
[ QR image ]

Device fingerprint
设备指纹
9c4e7a12d4c3
Show full fingerprint
显示完整指纹

[Waiting for a receiver...]  [Cancel invitation]
[等待接收方……]             [取消邀请]
```

短口令按三个词一组显示。复制按钮只复制短口令，并在复制后显示一次性提示。QR 只包含设计
文档规定的公开信封和 `qr_secret`。页面不显示完整 Ticket，不显示 Ticket 的可复制文本。

发送方可打开完整指纹详情。详情页提供逐组阅读布局和 `Copy full fingerprint`，复制后立即
显示隐私提示。窗口关闭、发送会话取消或邀请过期时清除短口令、QR 数据和临时密钥。

## 2. 接收方发现列表

### 2.1 设备列表

```text
Nearby devices
附近设备

Office Mac       9c4e7a12d4c3   expires 09:42
办公室 Mac       9c4e7a12d4c3   09:42 后过期

Another device   1a20b3c4d5e6   expires 08:11
另一台设备       1a20b3c4d5e6   08:11 后过期

[Enter address manually]  [Use an existing ticket]
[手动输入地址]             [使用已有票据]
```

列表项显示发送方标签、短指纹、剩余时间和发现路径。列表不显示文件名、Ticket、短口令或
内容摘要。设备排序按最近发现时间，不把标签或短指纹当作可信身份。

发现数据异常、超长、过期或重复时，列表只显示稳定错误类别。用户可以继续使用手工地址或
现有 Ticket 入口。

### 2.2 键盘和无障碍要求

- 列表项使用可聚焦按钮，Accessible name 包含发送方标签、短指纹和剩余时间。
- 方向键移动焦点，Enter 打开核对页面，Escape 返回列表。
- 过期倒计时使用状态通知更新，不在每秒改变焦点或重复朗读整页。
- QR 扫描按钮提供 `Scan QR code` 和 `扫描 QR` 标签，扫描失败保留手工输入入口。
- 短指纹使用分组朗读文本，完整指纹详情提供复制和关闭按钮。

## 3. 接收方核对页面

```text
Verify sender
核对发送方

Sender
发送方
Office Mac

Fingerprint
设备指纹
9c4e7a12d4c3
Show full fingerprint
显示完整指纹

Enter the six-word code or scan the QR code.
输入六个单词的短口令，或扫描 QR。

[ alpha river cedar stone ... ]  [Scan QR]
[ 输入短口令                 ]  [扫描 QR]

[Verify]  [Back]
[验证]    [返回]
```

验证按钮在输入规范化完成前保持禁用。错误口令只显示 `Verification failed` 和 `验证失败`。
页面不显示 PAKE 失败原因，不回显用户输入，不增加自动重试。指纹不匹配时页面停止确认，
显示 `Device fingerprint does not match` 和 `设备指纹不匹配`。

验证成功后，接收方界面进入内容摘要状态。PAKE 会话仍然等待发送方确认。

## 4. 发送方确认页面

发送方收到 PAKE 成功请求后显示以下内容。

```text
Receiver request
接收方请求

A device wants to receive this transfer.
一台设备请求接收此传输。

Receiver fingerprint
接收设备指纹
51d2a8c0e4f1
Show full fingerprint
显示完整指纹

The receiver has verified your fingerprint.
接收方已核对你的设备指纹。

[Allow this device]  [Reject]
[允许此设备]        [拒绝]
```

发送方确认前只显示接收设备临时指纹、连接状态和邀请剩余时间。发送方确认后，适配器才允许
交付加密 Ticket 载荷。拒绝后邀请进入 `revoked`，重复请求显示 `invitation_used` 或
`user_rejected`，不暴露当前状态的更多细节。

## 5. 接收方内容确认页面

发送方确认后，接收方显示 PAKE 解密得到的最小摘要。

```text
Confirm receive
确认接收

Type
类型
Folder / 文件夹

Files
文件数
12

Total size
总大小
1 MiB

Content fingerprint
内容指纹
696629d7b9e5…db681b71

The sender will not receive your output path.
发送方不会收到你的输出路径。

[Receive]  [Reject]
[接收]    [拒绝]
```

接收按钮触发现有 `receive(ticket, options)`。输出目录、冲突策略和恢复缓存属于 Core 接收
选项，界面继续使用现有设置。接收方拒绝时清除当前邀请会话，不调用 Core。

内容摘要页面不显示文件名。TM1 manifest 的文件名和目录结构只在 Core 完成校验后进入本地
导出流程。内容指纹使用截短展示，详情页可以显示完整 BLAKE3。

## 6. 进度和终态

接收确认后使用现有事件信封驱动页面。

| Core 事件 | English | 简体中文 | 页面动作 |
| --- | --- | --- | --- |
| `progress` | Receiving 42% | 正在接收 42% | 显示处理字节和总大小，进度不能回退 |
| `completed` | Receive complete | 接收完成 | 显示本地导出结果和关闭按钮 |
| `failed` | Receive failed | 接收失败 | 显示稳定错误码和可重试动作 |
| `cancelled` | Receive cancelled | 接收已取消 | 显示取消原因和关闭按钮 |
| `timeout` | Invitation expired | 邀请已过期 | 清除邀请状态，提供重新发现入口 |

Core 可重试失败时，当前已认证会话可以继续使用已经交付的 Ticket。界面显示重试状态，不重新
要求短口令，不重新打开已使用邀请。

## 7. 页面状态和错误映射

| 状态 | 发送方 UI | 接收方 UI | 可用动作 |
| --- | --- | --- | --- |
| `created` | 创建页面 | 设备列表 | 创建或选择邀请 |
| `published` | 发布页面 | 设备列表或核对页面 | 等待、取消、输入或扫描 |
| `authenticated` | 接收方确认页面 | 内容摘要页面 | 双方确认或拒绝 |
| `accepted` | 发送状态页面 | 接收进度页面 | 使用当前 Ticket 重试 Core |
| `used` | 结果页面 | 结果页面 | 查看结果、关闭 |
| `expired` | 过期提示 | 过期提示 | 重新创建或重新发现 |
| `revoked` | 撤销提示 | 拒绝提示 | 关闭或使用已有 Ticket |

错误文案使用设计文档中的稳定错误码。原始网络错误、PAKE 堆栈、Ticket 内容和本地绝对路径
不进入用户文案。

## 8. 原型验收

- 发送方可以创建、发布、取消和过期邀请，页面不会显示完整 Ticket。
- 接收方可以从发现列表进入核对页面，也可以使用 QR、手工地址和现有 Ticket 回退。
- 双方都能看到对应临时指纹。发送方确认发生在 Ticket 交付前。
- 错误口令、指纹不匹配、拒绝、过期、重复请求和 Core 重试都有明确页面状态。
- 键盘操作、焦点顺序、Accessible name、English 和简体中文文案通过检查。
- 页面截图和真实窗口操作日志由 AlterSendmer 提供，sendmer Core 不复制界面状态。

实现前必须完成独立安全评审。评审通过后，AlterSendmer 可以按本原型实现适配器和页面，
并继续使用现有 sendmer Core API。
