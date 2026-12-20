# Sendmer [![][img_crates]][crates] [![][img_doc]][doc]

[English](README.md) | 中文

Sendmer 是一个基于 [iroh](https://crates.io/crates/iroh) 和 [iroh-blobs](https://crates.io/crates/iroh-blobs) 的轻量级文件传输工具，同时也提供可复用的 Rust 库 API。

它基于 [n0-computer/sendme v0.31.0](https://github.com/n0-computer/sendme/commit/6e50167a8a4d45736179cce3d8d5fd803c87c24e) 演进而来，目前代码已经整理为更清晰的 library + CLI 结构。

## 特性

- 一条命令发送单个文件或整个目录
- 通过 iroh 自动进行 NAT 穿透和打洞，失败时回退到 relay
- 基于 `iroh-blobs` 的 blake3 校验流式传输
- 可复用的 Rust API：以 `send_handle(path, options)` 和 `receive(ticket, options)` 为规范入口
- 带有有序会话和结构化错误的版本化传输事件
- 支持 sender 共享上传限速、CLI 进度显示和剪贴板辅助
- 可选的 TM1 传输清单，用于保留空目录和可移植文件元数据
- 可选的交互式单文件邀请：六词短口令、独立可信完整指纹、双方明确批准及显式签名恢复

sendmer 使用 256 位节点 ID，因此 ticket 在 IP 地址变化后仍可继续使用。连接使用 TLS 加密。

## 安装

以下固定版本示例对应[已发布的不可变正式版本 v0.14.1](https://github.com/bruceblink/sendmer/releases/tag/v0.14.1)。开发分支不是正式发行。研发中的目录邀请和发现适配器尚未发行。支持目标、完整性核验与回退见[部署与安装手册](docs/DEPLOYMENT.md)。

### Windows（PowerShell）

```powershell
# 固定安装器和发布版本
$env:SENDMER_VERSION="v0.14.1"
iwr https://raw.githubusercontent.com/bruceblink/sendmer/v0.14.1/install.ps1 -useb | iex
```

Git Bash、MSYS2 或 Cygwin 请改用 shell 安装器，并确保已安装 `unzip`。该安装器与 PowerShell 一样安装 Windows x86_64 MSVC 资产；GNU 目标需要单独下载并核验：

```bash
export SENDMER_VERSION=v0.14.1
curl -fsSL https://raw.githubusercontent.com/bruceblink/sendmer/v0.14.1/install.sh | bash
```

安装器会在解压前使用 Sigstore 校验归档、SBOM 和 SLSA provenance。
安装器会下载固定版本的 Cosign，并校验 Cosign 的 SHA-256。
必须设置 `SENDMER_VERSION`。只有在明确需要跟随最新版本时，才设置
`SENDMER_ALLOW_LATEST=1`。

默认安装路径：

```powershell
C:\Users\<用户名>\.sendmer\bin\sendmer.exe
```

安装后：

- 如有需要，将 `$InstallDir` 加入 `PATH`
- 重启终端
- 运行 `sendmer --help`

### Linux / macOS

macOS 预编译发布资产仅支持 Apple Silicon（ARM64）。请在原生 ARM64 Shell 中运行安装器；不支持 Intel 和 Rosetta x86_64 安装目标。

```bash
export SENDMER_VERSION=v0.14.1
curl -fsSL https://raw.githubusercontent.com/bruceblink/sendmer/v0.14.1/install.sh | bash
```

安装器会在安装前校验归档、SBOM 和 SLSA provenance。
安装器会下载固定版本的 Cosign，并校验 Cosign 的 SHA-256。
必须设置 `SENDMER_VERSION`。只有在明确需要跟随最新版本时，才设置
`SENDMER_ALLOW_LATEST=1`。

默认安装路径：

```bash
~/.sendmer/bin/sendmer
```

如有需要，将其加入 shell 配置：

```bash
export PATH="$HOME/.sendmer/bin:$PATH"
```

然后验证：

```bash
sendmer --help
```

### Cargo

```bash
cargo install sendmer --version 0.14.1 --locked --all-features
```

## 用法

常规命令只需要文件路径或传输票据。使用 `sendmer send -h` 或 `sendmer receive -h`
查看简短帮助。使用 `--help` 代替 `-h` 查看全部高级参数。已有参数和默认值保持不变。

### 交互式单文件邀请（v0.14.1）

正式发行构建包含可选的 `invitation` Cargo 特性。源码构建：

```bash
cargo build --locked --features invitation --bin sendmer
sendmer invite --help
```

双方必须使用交互式终端。邀请仅支持单个普通文件，不提供目录邀请、
自动发现或仅凭口令访问的远程服务。以下示例使用 IPv4 回环地址，
适用于同一主机的两个终端。跨主机时，发送端选择具体可达的本地 IP，
接收端使用发送端打印的可达控制地址。

```bash
sendmer invite send 127.0.0.1:0 ./payload.bin 1048576 1048576 300 --direct
```

最后三个位置参数分别为文件字节上限、导入内存字节上限和邀请有效期（秒）。
端口 0 表示自动选择端口。接收者通过独立可信渠道核对完整的 64 个十六进制
字符指纹（256 bit）。不要仅因指纹与口令一同传来就信任该指纹。
私下传递生成的六词短口令，只在接收端隐藏提示中输入。

```bash
sendmer invite receive '<REMOTE_IP:PORT>' '<TRUSTED_PIN_HEX>' ./output 1048576 --direct
```

双方核对已认证对端、文件大小和 TM1 根摘要，在各自确认提示出现后
重新输入 `ALLOW`。发送端仅在验证签名回执并完成资源结算后报告成功。
接收端本地导出成功不代表远端已验证回执。原直接 Ticket 命令和默认行为不变。

**可选签名恢复。** 默认关闭。发送端添加 `--allow-resume`，接收端添加
`--resume --cache-dir <ABS_CACHE_DIR> --download-idle-timeout-ms 10000`，
并使用绝对输出路径。输出目录与缓存目录必须分离，不得相互包含，
且均由接收者控制。仅在真实符合条件的空闲超时、已验证部分缓存、
严格结算及原发送端签名许可同时成立时，才允许在原有效期内进行一次额外接收。
这不是无人值守的恢复服务。失败或取消可能保留已验证的部分数据；
缓存不是加密保险库。撤销无法召回已经交付给对端的 bearer Ticket。

只有明确禁用 relay 时才在双方使用 `--direct`；该选项不使控制 TCP
监听器自动穿透 NAT。邀请命令不提供自动发现、目录、桌面端、浏览器或批量传输。

### 发送

```bash
sendmer send <文件或目录>
```

该命令会启动一个临时 iroh 提供端，导入指定文件或目录，并输出带 ticket 的接收命令。

示例：

```bash
sendmer send ./my-folder
```

典型输出：

```text
imported directory my-folder, 12.3 MiB, hash <hash>
to get this data, use
sendmer receive blob:...
```

发送端会持续运行，直到你使用 `Ctrl+C` 主动停止。停止后会关闭临时 provider，并删除位于系统临时目录下的 blob 存储目录。

### 接收

```bash
sendmer receive <ticket>
```

该命令默认会把数据下载到当前工作目录。
你也可以用 `--output-dir <path>` 指定下载目标目录。
相对路径按接收进程的当前工作目录解析。

示例：

```bash
sendmer receive <ticket>
```

接收过程默认使用临时 iroh store。只有所有导出条目都报告完成后，才会把文件或目录发布到最终目标；接收失败会清理临时数据，不会替换已有目标。使用 `--cache-dir <path>` 可显式保留失败或取消前已经验证的数据；后续进程接收相同内容时会重新打开该 store，成功导出后则删除已完成的缓存条目。

默认的旧 collection 模式要求目录包含常规文件。由于该格式不能安全保留目录元数据，sendmer
会拒绝空目录、含空子目录的目录和符号链接。使用 `sendmer send --manifest <文件或目录>`
可显式启用 v0.10 TM1 传输清单，从而保留空目录和受支持的文件元数据；符号链接以及无法
安全还原的路径仍会被拒绝。

## 高级参数参考

`send` 和 `receive` 共同支持：

- `--no-progress`：关闭 CLI 进度显示
- `--json-events`：将版本化传输事件信封作为实时刷新的 JSON Lines 输出到 stdout，不显示进度条；日志和人类可读命令结果仍写入 stderr
- `-v` / `-vv`：提高日志详细程度
- `--relay <default|disabled|url>`：控制 relay 使用方式
- `--magic-ipv4-addr <addr>`：绑定固定 IPv4 地址
- `--magic-ipv6-addr <addr>`：绑定固定 IPv6 地址
- `--show-secret`：打印当前进程使用的 secret key
- `--format <hex|cid>`：选择 hash 输出格式；只影响 `send` 打印的 hash，`receive` 会忽略该参数

仅 `receive` 支持：

- `--output-dir <path>`：指定接收文件的输出目录（默认：当前工作目录）
- `--max-files <count>`：当普通文件数量超过接收端上限时拒绝传输
- `--max-total-size <bytes>`：当普通文件 payload 总大小超过接收端上限时拒绝传输
- `--retry-limit <count>`：blob 下载阶段的最大尝试次数（默认：`3`）
- `--retry-backoff-ms <milliseconds>`：两次 blob 下载尝试之间的等待时间（默认：`250`）
- `--connect-timeout-ms <milliseconds>`：每次连接发送端的可选超时
- `--metadata-timeout-ms <milliseconds>`：获取 collection 元数据的可选超时
- `--download-idle-timeout-ms <milliseconds>`：下载流长期没有更新时的可选超时
- `--cache-dir <path>`：显式启用按内容寻址的持久接收缓存，用于跨进程续传
- `--cache-ttl-seconds <seconds>`：记录供后续清理使用的缓存 TTL（默认：`604800`，最小 `1` 秒；仅与 `--cache-dir` 一起生效）

### 接收安全语义

本版本唯一支持的冲突策略是 **fail**。最终目标已存在为文件、目录或符号链接时，接收会失败并保持原内容不变；sendmer 不会合并、重命名、跳过或覆盖已有目标。含多个顶层根的外部 collection 也会被拒绝，因为它们不能作为一个原子目标提交。

重试会复用同一次 receive 进程已经获得的数据。跨进程续传必须显式启用：后续 receive 为相同内容配置同一个私有 `--cache-dir`。失败或取消会保留已验证范围，成功接收会删除已完成的缓存条目，尚有缺失数据时发送端仍需可达。

持久缓存条目另存有界辅助恢复记录 `recovery.json`，保存已验证范围和接收会话终态。
iroh store 仍是实际缺失数据的唯一依据；快照缺失、过期、损坏或 schema 不支持时不会跳过未验证的数据。
设置 `SENDMER_DISABLE_RECOVERY_SNAPSHOT=1` 可关闭快照读写，原有持久缓存及断点续传仍可使用。
TTL 清理和成功接收后的条目清理规则保持有效。

打开持久缓存时会自动清理过期条目，也可以显式执行同一套维护逻辑：

```bash
sendmer cache prune --cache-dir <path>
```

清理使用每个条目记录的 TTL，跳过活跃条目，并保留损坏或未来 schema 数据而不进行猜测。缓存格式、隐私边界以及中断/重启 E2E 统一定义在[主线设计与开发计划](docs/MAINLINE.md)中。

持久缓存的硬上限为 64 GiB，打开缓存时还必须保留至少 512 MiB 可用空间。检查失败时会在创建接收 store 前停止，并保留已有缓存条目。

仅 `send` 支持：

- `--ticket-type <id|RelayAndAddresses|relay|addresses>`：控制 ticket 中包含的地址信息；组合模式当前必须使用精确的 `RelayAndAddresses` 写法
- `--max-upload-rate <bytes-per-second>`：可选地限制发送端所有接收方共享的 payload 总上传速率；不包含协议开销
- `--max-receivers <count>`：可选地限制同时活动的接收方连接数；接收方断开后会释放名额
- `--max-files <count>`：可选地限制共享路径中的普通文件数量；超过上限会在网络和临时存储初始化前拒绝
- `--max-total-size <bytes>`：可选地限制共享路径中普通文件的总 payload 大小；超过上限会在网络和临时存储初始化前拒绝
- `--max-import-memory <bytes>`：可选地限制并行 sender 导入任务估算的普通文件字节预算；这是导入工作集上限，不是进程 RSS 上限
- `--session-lifetime-seconds <seconds>`：可选地在共享就绪后按固定生命周期关闭 sender；零值会被拒绝，接收方活动不会延长生命周期
- `--manifest`：显式启用 v0.10 TM1 传输清单，以保留空目录和可移植文件元数据；默认仍使用旧 collection 模式
- `--clipboard`：把生成的 `sendmer receive ...` 命令复制到剪贴板（启用 `clipboard` feature 时可用，正式发布二进制已启用）

## 构建 feature

正式发布二进制显式启用全部 feature，保留 clipboard、TM1 和持久接收恢复。
源码默认构建只包含基础 CLI；仅作为库使用时设置 `default-features = false`，
按需启用 `manifest` 和 `persistent-recovery`。旧 `clipboard` feature 保留并依赖 `cli`。
JSON Lines、终端诊断和自更新属于 CLI 实现，不是核心库依赖。
未启用的 TM1 和持久缓存请求明确失败，不静默降级，也不跳过数据校验。

## 作为库使用

该 crate 同时导出了一组简洁的 Rust API。新的 GUI 或服务集成建议使用 `SendHandle`，
显式关闭临时 provider，而不依赖 iroh 内部句柄：

```rust
use std::path::PathBuf;
use sendmer::{send_handle, SendOptions};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let handle = send_handle(PathBuf::from("./my-file"), SendOptions::default()).await?;
    println!("sendmer receive {}", handle.ticket());
    handle.close().await?;
    Ok(())
}
```

旧的 crate 根级 `send` 函数和 `SendResult::shutdown` 在一个兼容周期内保留。
从 v0.13.0（C12.5）开始，主线将 `core` 改为私有模块；选项与领域类型从 crate 根部导入，
例如 `ReceiveRetryPolicy`、`EntryType`、`ParseTransferSessionIdError`；
manifest 模型从 `sendmer::manifest` 导入。兼容结果保留公开元数据和生命周期方法，
不再暴露 router、store、tag、后台任务或临时目录句柄。这是 Rust 源码兼容性变更，
不是传输协议变更。后续正式发布前需要明确版本迁移策略。接收端的主要入口是
`receive(ticket, options)`。GUI 和服务集成可以使用 `receive_with_events` 或
`receive_with_events_and_cancellation`。需要限制普通文件数量或 payload 总大小时，使用
`receive_with_limits_and_cancellation`；无需取消时传入 `None`，不修改 `ReceiveOptions`。

嵌入式调用方可设置 `SendOptions::session_lifetime`。生命周期到期后 router 会关闭，sender
发出一次不可重试的超时事件，并发布 `SenderTransferStatus::Expired`，调用方随后复用正常清理路径。

需要保留空目录或使用 v0.10 可移植元数据契约的嵌入式调用方可设置
`SendOptions::manifest_mode`。为保持兼容，默认仍使用旧的 file-only collection 格式。

调用 `SendHandle::cancel` 可主动撤销共享。它会先停止 provider，再关闭 router，因此撤销后旧
ticket 不能再建立新的接收连接。ticket 只在发送方 router 存活期间作为 bearer capability 有效，
不代表账号、持久 ACL 或撤销列表。

`TransferEvent` 现在是版本化 `TransferEventEnvelope` 的公开别名。每个 send 或 receive 会话
具有一个随机 `session_id`、严格递增的 `sequence`、显式阶段，并且 completed、failed、
cancelled 三种终态最多出现一个。失败事件包含 `TransferErrorCode`、失败阶段、可重试属性和
安全消息。消费者应匹配 `event.event`，不得解析错误文本。使用
`TransferEventStreamValidator` 可在更新 UI 或历史前拒绝重复序号、序号缺口、会话切换、非法阶段转换、进度越界和终态后
的迟到事件；首事件确定本会话的 sender/receiver 角色，后续角色变化也会拒绝。校验器针对一条
会话流保存状态，新传输开始时应创建新的校验器。共享状态机允许进度后出现元数据事件，
并允许重试失败报告较早的操作阶段。v0.13.0 的 C12.3 新增 `TransferEventStreamError::InvalidPhase`，
穷举匹配的 Rust 调用方需要增加分支；JSON schema 仍为 1。参见
[v0.8.0 迁移指南](docs/V0_8_MIGRATION.md)和可编译的
[`event_consumer` 示例](examples/event_consumer.rs)。
核心 tracing 的失败与清理诊断只保留稳定的错误类别、阶段、可重试属性和尝试次数，不包含
源/目标路径、ticket 或底层连接错误文本。

库层会 re-export：

- 参数和选项类型
- 传输事件类型、`EventEmitter` 与 `TransferEventStreamValidator`
- `send_handle`、`send_handle_with_events`、`receive`、`receive_with_events` 和
  `receive_with_events_and_cancellation`
- 配额入口 `receive_with_limits_and_cancellation`
- 已弃用兼容入口 `send`、`receive_with_cancellation`、`receive_with_limits`
- 推荐使用的 `SendHandle`，以及兼容用的 `SendResult` 与 `ReceiveResult`

## 功能状态与 ToDo List

已发布功能以 [v0.14.1](https://github.com/bruceblink/sendmer/releases/tag/v0.14.1) 为基线。
本清单仅汇总产品功能和研发状态；[主线开发计划](docs/MAINLINE.md) 是执行顺序及验收条件的唯一权威入口。
已完成研发切片不等于功能已经发行。

### 已发布功能（v0.14.1）

- [x] 直接 Ticket 文件及目录传输；iroh 直连、NAT 穿透和 relay 回退；BLAKE3 校验。
- [x] 可选 TM1 清单：空目录、可移植元数据、安全路径、原子 no-replace 导出。
- [x] 可选持久接收缓存与已验证缺失范围恢复；资源限额选项和结构化传输事件。
- [x] E13.1 交互式单文件邀请：独立可信完整指纹、短口令、双方明确批准、加密 Ticket、签名回执及显式签名恢复。

### 已验收研发里程碑（不代表新版本发行）

- [x] R13.1-DualPath 与 P13.1：隔离环境路径切换、恢复证据及独立导入/资源基准。
- [x] A13.1-A/B：发现公告契约及隔离 Linux IPv4 multicast 适配器；未提供正式发现 CLI。
- [x] E13.2-A/B：目录邀请设计、真实 TM1 摘要与授权绑定、接收预检及 provider 请求边界。
- [x] E13.2-C 发送前目录检查：根及嵌套符号链接不能获得授权；静态无效 TM1 来源在端点/存储初始化前拒绝，保留导入复验。候选及主线 CI 已核验（[PR #65](https://github.com/bruceblink/sendmer/pull/65)、[PR #66](https://github.com/bruceblink/sendmer/pull/66)）。

- [x] E13.2-C：目录接收与保存功能完善。多层目录、空目录、文件内容、可移植元数据、已有目标保护、无效清单拒绝、保存中途故障清理和完整缓存重新保存均已完成候选及独立主线验收；尚未发行。见[阶段验收与恢复计划](docs/62-e132c-exit-e132d-plan.md)。

### 待完成功能与验收项

- [ ] **E13.2-D（当前）：目录传输取消与恢复功能完善。** 真实传输取消、部分缓存复验和显式 Core 缺失范围重新接收已通过跨平台验收（[PR #73](https://github.com/bruceblink/sendmer/pull/73)）。认证目录控制服务关闭及发送方撤销已通过跨平台验收（[PR #74](https://github.com/bruceblink/sendmer/pull/74)）。重复认证拒绝和目录恢复禁用已通过跨平台验收（[PR #75](https://github.com/bruceblink/sendmer/pull/75)）。目录缓存观察原型已通过跨平台验收（[PR #76](https://github.com/bruceblink/sendmer/pull/76)）。独立 Core 目录恢复凭证及一次性消费接口已通过候选和独立主线 CI（[PR #77](https://github.com/bruceblink/sendmer/pull/77)）。目录专用签名编码测试原型和 listener 时序修复已通过候选及独立主线 CI（[PR #78](https://github.com/bruceblink/sendmer/pull/78)）。原已批准目录交付的一次性授权测试组合已通过候选及独立主线 CI（[PR #79](https://github.com/bruceblink/sendmer/pull/79)）。目录恢复能力契约测试原型已通过候选及独立主线 CI（[PR #80](https://github.com/bruceblink/sendmer/pull/80)）。独立 bootstrap 测试原型已通过候选及独立主线 CI（[PR #81](https://github.com/bruceblink/sendmer/pull/81)）。原认证会话与目录恢复能力绑定测试组合已通过全量候选 CI 并合并（[PR #82](https://github.com/bruceblink/sendmer/pull/82)）。真实控制连接测试原型已通过全量候选及独立主线 CI（[PR #83](https://github.com/bruceblink/sendmer/pull/83)）。Registry 所有权测试原型已通过全量候选及独立主线 CI（[PR #84](https://github.com/bruceblink/sendmer/pull/84)）。Worker 与真实 provider 槽测试原型已通过全量候选及独立主线 CI（[PR #85](https://github.com/bruceblink/sendmer/pull/85)）。原一次性签名许可及取消凭证拒绝测试原型已通过全量候选及独立主线 CI（[PR #86](https://github.com/bruceblink/sendmer/pull/86)）。root 测试专用真实空闲超时凭证、原签名许可、按值调用第二次 Core 及独立缺失范围 GET 核查已通过候选及独立主线验收（[PR #87](https://github.com/bruceblink/sendmer/pull/87)）。合规接收端许可前和验签后但 Core 消费前撤销已通过候选及独立主线验收（[PR #88](https://github.com/bruceblink/sendmer/pull/88)）。真实 Core 超时后发送端拒绝许可及 Wire 签名许可篡改已通过候选及独立主线验收（[PR #89](https://github.com/bruceblink/sendmer/pull/89)）。第二次实际缺失范围 GET 执行中撤销原控制及真实取消结算已通过候选及独立主线验收（[PR #90](https://github.com/bruceblink/sendmer/pull/90)）。原控制保持存活时第二次真实空闲超时、缓存保留、无第三次 GET 或许可已通过候选及独立主线验收（[PR #91](https://github.com/bruceblink/sendmer/pull/91)）。实际恢复后原签名收据及最终 Registry 结算已通过候选及独立主线验收（[PR #92](https://github.com/bruceblink/sendmer/pull/92)）。实际恢复后篡改原签名收据拒绝及失败结算已通过候选及独立主线验收（[PR #93](https://github.com/bruceblink/sendmer/pull/93)）。有效原签名收据验签后、交付完成前 Registry 撤销已通过全量候选及独立主线验收（[PR #94](https://github.com/bruceblink/sendmer/pull/94)）。真实 CandidateWorker 普通目录接收后原收据成功结算与 Registry 撤销取消对照已通过全量候选及独立主线验收（[PR #95](https://github.com/bruceblink/sendmer/pull/95)）。有效收据验签后、交付完成前原控制连接关闭已通过候选及独立主线验收（[PR #96](https://github.com/bruceblink/sendmer/pull/96)），首次 macOS 间歇性失败及重跑见 [86](docs/86-e132d-worker-receipt-control-close.md)。root 目录恢复停顿夹具按独立缺失范围绑定已通过全量候选及独立主线验收（[PR #97](https://github.com/bruceblink/sendmer/pull/97)）。PR #98 POSIX 真实 CandidateWorker 超时、原签名授权、受检恢复与收据结算已通过候选并合并（[88](docs/88-e132d-posix-candidate-worker-recovery.md)），独立主线验收通过。PR #100 实际 BAO 导出范围已通过候选及独立主线验收（[90](docs/90-e132d-candidate-worker-resume-bao-ranges.md)）。PR #101 Windows 原生 CandidateWorker 超时恢复正向和无效收据测试已通过候选 20/20、PAKE 4/4 及独立主线 8/8、PAKE 1/1（[91](docs/91-e132d-windows-candidate-worker-recovery.md)）。PR #105 实际 CandidateWorker 两轮解码 GetRequest 序列及连接代次复验已通过全量候选 20/20、PAKE 4/4 和独立 main 8/8、PAKE 1/1（Windows GNU Nightly 原提交失败作业重跑通过）。该证据不等于原始网络帧字节验证或生产目录恢复。 见 [93](docs/93-e132d-candidate-wire-sequence.md)。Windows 测试辅助进程回收、结构化 GET 最终结算快照、Core 恢复诊断的局部捕获与脱敏均已通过全量候选及独立主线验收（[PR #106](https://github.com/bruceblink/sendmer/pull/106)、[PR #107](https://github.com/bruceblink/sendmer/pull/107)、[PR #108](https://github.com/bruceblink/sendmer/pull/108)、[PR #109](https://github.com/bruceblink/sendmer/pull/109)），见 [97](docs/97-e132d-core-diagnostic-regression.md)。原始 Wire 帧字节核对及生产适配器接入仍待完成。生产目录恢复仍禁用。
- [ ] E13.2-D 第 3 项：可信本地 profile 选择与 Registry 绑定已通过 Rust 1.100.1 Windows MSVC 本地验收。根 workspace 全量测试 588 项通过、0 项失败、12 项忽略；格式检查、全功能 `check` 和严格 Clippy 通过。独立 invitation workspace 三种配置和 PAKE 原型的本地测试及严格检查也通过。Legacy 入口仍默认 schema 2 / `SMI3`。DirectoryV1 仅在测试构建中存在，并在 PAKE 后、目录摘要及 Ticket/Core 之前失败关闭；旧恢复许可拒绝 DirectoryV1。目录邀请和生产目录恢复仍未开放；未核验跨平台生产接入或远端 CI。见[验收记录 100](docs/100-e132d-trusted-profile-registry.md)。
- [ ] E13.2-E/F：受保护邀请二维码与适配器接入评估、目录邀请完整跨平台验收。
- [ ] A13.1-C–F 与 D13.1：有界发现会话注册、回退、邀请接入及端到端验收；后续需独立明确实施范围。见[发现计划](docs/plan/05-local-discovery.md)。
- [ ] T13.1：文本、作为文本处理的链接、批量文件及目录输入，遵守[设计和验收条件](docs/plan/07-text-and-batch-input.md)。
- [ ] I13.1：库接入、互通与移动端评估。见[接入计划](docs/plan/08-interoperability-and-mobile.md)。
- [ ] W13.1 / O13.1：浏览器接收与连接/relay 可行性，尚非已承诺生产功能。见[浏览器与连接计划](docs/plan/09-web-and-connectivity.md)。

物理网络、真实设备及断电实验在没有证据时明确标记未验证，见[外部验证与风险](docs/plan/10-external-validation-and-risks.md)。
仅在[Release 发布规范](docs/RELEASE.md)规定的门禁通过后发行；功能清单不承诺具体版本号或发布日期。

## 开发

- [DEVELOPMENT.md](DEVELOPMENT.md)
- [主线设计与开发计划](docs/MAINLINE.md)
- [变更日志：已发行和未发行](CHANGELOG.md)
- [Release 发布规范](docs/RELEASE.md)
- [部署与安装手册](docs/DEPLOYMENT.md)
- [v0.8.0 迁移指南](docs/V0_8_MIGRATION.md)

## License

[GNU Affero 通用公共许可证 v3.0（仅限此版本，AGPL-3.0-only）](LICENSE)

[![Sponsor](https://img.shields.io/badge/sponsor-30363D?style=for-the-badge&logo=GitHub-Sponsors&logoColor=#EA4AAA)](https://github.com/sponsors/bruceblink) [![Buy Me Coffee](https://img.shields.io/badge/Buy%20Me%20Coffee-FF5A5F?style=for-the-badge&logo=coffee&logoColor=FFFFFF)](https://buymeacoffee.com/bruceblink)

## Contributors

<a href="https://github.com/bruceblink/sendmer/graphs/contributors">
  <img src="https://contrib.rocks/image?repo=bruceblink/sendmer" alt="bruceblink/sendmer"/>
</a>

[img_crates]: https://img.shields.io/crates/v/sendmer.svg
[img_doc]: https://img.shields.io/badge/rust-documentation-blue.svg

[crates]: https://crates.io/crates/sendmer
[doc]: https://docs.rs/sendmer/
