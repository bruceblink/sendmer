# 历史质量改进、弱网及发布路线

> 历史快照，仅供追溯，不是当前执行指令。
> 来源：main 4e945767595e5347fd8662012b8b8abaefeff946 的 docs/MAINLINE.md 第 1615–2137 行。
> [当前主线索引](../../MAINLINE.md) · [历史索引](../90-history-index.md)

---


## 7. 历史质量改进记录与补充验收

本节保留 2026-08-26 起的历史批次、测试证据和发布记录。当前后续开发以第 1.2 节的 C12 批次为准，
本节中的旧批次状态只用于回溯，不覆盖新的优先级和验收条件。

### 7.1 阶段目标与版本策略

2026-10-08 调整开发重点：sendmer 后续功能优先改善核心库的传输性能、资源使用、重试、取消
和清理稳定性。常规发送与接收继续使用 `sendmer send <PATH>` 和 `sendmer receive <TICKET>`。
核心改进优先使用合理默认值和库 API，不因内部实现改进增加 CLI 参数。

本次 CLI 简化范围：`-h` 只展示常用选项和最短示例；现有 `--help` 展示完整高级选项。
已有参数的解析和默认传输行为保持兼容。验收使用真实 CLI 子进程检查短帮助、完整帮助和
最短命令解析；不增加参数或配置文件。格式、Clippy、build 和参数回归通过后，帮助简化作为
独立提交交付；回退只涉及帮助分层、示例和对应文档。

2026-10-08 本批收尾记录：格式、Clippy、build/check、文档和 MSRV `1.91.0` 检查通过。
完整测试在 `TOKIO_WORKER_THREADS=2`、`CARGO_INCREMENTAL=0` 和 `--test-threads=1` 条件下
通过：库 159 项、二进制 5 项、CLI 26 项、帮助 3 项。无默认 feature 的帮助测试另有 3 项通过。
默认并行运行仍有取消接收用例在 30 秒内无 payload 进度的问题；该结果保持未通过，不能以
串行结果替代。relay 和弱网测试未启用，GUI 验收不适用。
按本次收尾要求先提交并推送当前代码；依赖升级、RustSec 审计和新版本发布留待后续，
本批不创建新版本标签，也不宣称 C11.1 或整个下一阶段已完成。

2026-10-09 依赖锁文件更新：在保持 `iroh = "1"`、`iroh-blobs = "0.103"`、MSRV `1.91`
和公开 API 不变的前提下，锁定 `crossbeam-epoch 0.9.20`、`h2 0.4.16`、`rustls 0.23.45`、
`rustls-webpki 0.103.14`、`lru 0.18.2`、`plist 1.10.0` 和 `quick-xml 0.41.0`。这些更新
覆盖本批已识别的修复版本下界，并保持 macOS `plist` 路径的兼容约束。依赖变更只修改
`Cargo.lock`，不增加 CLI 参数。完整 RustSec 数据库审计按本阶段用户指令暂缓，发布前必须
重新运行审计并记录剩余的未维护依赖、yanked 版本和最终结果。

2026-10-09 版本决策：发布 `v0.11.0`。新增 `TransferEventStreamError::RoleChanged` 是公开枚举
变化，可能要求下游穷举匹配增加分支；README、迁移指南、事件 fixture 和版本矩阵已同步。
发布 tag 只允许指向通过 release workflow 所有检查的提交。

发布结果：`v0.11.0` 的 quality gate、六平台构建、Sigstore 签名、SBOM、provenance、Release
创建和 crates.io 发布均成功。Release 地址为
[`github.com/bruceblink/sendmer/releases/tag/v0.11.0`](https://github.com/bruceblink/sendmer/releases/tag/v0.11.0)。
本地 RustSec 审计仍按用户指令暂缓；yanked 依赖警告已由 `cargo package` 记录，后续依赖维护批次
需要单独处理。

本阶段以已发布的 `sendmer v0.10.0` 和 `AlterSendmer v0.6.0` 为稳定基线，先提升桌面端的
可用性、可访问性和诊断质量，再用可复现证据决定是否需要新的核心版本。默认策略如下：

1. 只改 AlterSendmer 的界面、偏好、历史或打包行为时，发布桌面补丁或次版本，不升级 sendmer。
2. 只修复 sendmer 中可复现的回归、清理、跨平台或发布工程问题时，按 SemVer 评估
   `v0.10.1`；修复必须保持已有公开接口和默认行为。
3. 本阶段已发布 `sendmer v0.11.0`，因为事件流错误枚举新增公开变体，穷举匹配的消费者需要迁移；
   tag、Release、资产和 crates.io 版本已经完成回读。

本阶段不以增加协议功能数量为完成标准，而以用户可完成一次可靠传输、开发者可消费稳定事件、
维护者可复现发布结果为完成标准。每个批次均须有负责人、前置条件、出口证据和失败处理。

### 7.2 开发批次

| 批次 | 状态 | 负责仓库 | 主要工作 | 前置条件 | 出口证据 |
| --- | --- | --- | --- | --- | --- |
| N11.0 基线冻结 | 已完成本次整理 | 两个仓库 | 记录版本、tag、依赖来源、测试矩阵、未完成项和敏感信息清单；清除旧计划引用 | `v0.10.0`、`AlterSendmer v0.6.0` 可回读 | 本文件基线记录、干净工作区、链接检查和公开 API 清单 |
| A11.1 桌面质量 | 进行中 | AlterSendmer | 长 ticket、键盘焦点、AccessKit 标签、最小窗口、高 DPI、21 种语言、历史/偏好迁移、诊断导出、退出清理和更新失败恢复 | N11.0；不需要新的 sendmer API | Windows 真实截图与操作日志、Linux/macOS 原生 CI、locale 完整性和隐私检查 |
| C11.1 核心可靠性 | 进行中 | sendmer | 补齐 sender 中断/过期、receiver 取消/重试、持久缓存恢复、接收方上限释放、staging 清理和冲突保护的跨进程回归；只修复可复现问题 | N11.0；发现缺陷时建立最小复现 | locked workspace 测试、失败日志、无半导出、无临时目录泄漏、目标内容不变 |
| C11.2 可观测性评审 | 进行中 | sendmer 与 AlterSendmer | 固定 JSON Lines 的 stdout/stderr 边界、schema `1` 序号/终态、结构化错误和敏感字段脱敏；评估是否需要新的缓存诊断或运行时控制 API | C11.1；新 API 必须先在本文件冻结边界 | rustdoc、可编译示例、事件 fixture、未知字段/乱序事件测试和迁移说明 |
| R11.1 发布可复现性 | `v0.11.0` 已完成 | sendmer | 维护六平台 CI、安装器失败清理、release notes、checksum、签名、SBOM、provenance 和重跑幂等性 | A11.1/C11.1/C11.2 相关批次通过 | actionlint、版本/资产/安装器测试、release rehearsal、workflow `37939914533` 和 36 个资产 |
| D11.1 版本决策 | `v0.11.0` 已完成 | sendmer | 发布 `0.11.0`，同步 README、版本矩阵、迁移入口和 Release notes | R11.1 发布检查通过 | tag、crate、Release、依赖解析可回读 |

每个批次只解决一个可验收主题。测试、原生验收或发布证据缺失时，批次保持“进行中”，不得
通过文档措辞标记为完成；relay 或弱网服务不可达时只记录“未执行”和前置条件。

### 7.3 批次实施细则

#### N11.0：基线冻结

- 核对 `Cargo.toml`、`Cargo.lock`、crates.io source、远端 tag、GitHub Release 和两个仓库的
  `main` 状态；记录核对日期和提交，而不是沿用旧执行记录中的数字。
- 建立公开 API 使用清单：`SendOptions`、`ReceiveOptions`、`SendHandle`、
  `ReceiveCacheOptions`、`TransferEventEnvelope`、`TransferEventStreamValidator`、
  `TransferEventStreamError`、`TransferError` 和 `prune_receive_cache`。
- 建立日志脱敏清单：完整 ticket、绝对路径、节点密钥、relay token、底层连接标识和缓存内部
  路径不得进入事件、历史、诊断导出或 Release 产物。
- 将过时的下一阶段文件从仓库移除；版本设计、迁移指南和历史 Release Notes 仍按其用途保留，
  不把它们当作当前开发计划。

出口条件：两个仓库版本和远端状态有可回读记录；`rg` 找不到已删除计划的引用；本文件成为唯一
当前计划来源。

#### A11.1：桌面质量

- 长 ticket 输入、粘贴、选择、错误摘要和重试按钮在默认窗口、最小窗口和高 DPI 下不遮挡，
  旧 generation 的异步结果不能覆盖新任务。
- 为键盘焦点、AccessKit 标签、语言浮层和帮助展开补齐可重复验收；English 和简体中文必须
  覆盖新增文案，其余 locale 保持完整性检查通过。
- 偏好和旧历史 JSON 使用兼容默认值；诊断导出只包含角色、阶段、错误码、序号、耗时和安全
  摘要，不复制 ticket、绝对路径或内部缓存字段。
- 应用退出先停止 sender、再取消并等待 receiver，更新下载或校验失败后保留可恢复状态。

截至 2026-08-26，AlterSendmer 已完成诊断导出字段和不覆盖保存路径的代码实现，并通过
workspace check、Clippy、测试和隐私字段回归；长 ticket、可访问性、原生窗口截图、退出清理
和更新失败恢复仍保持进行中，不能据此宣称 A11.1 完成。

出口条件：Windows 截图和操作日志覆盖默认/最小窗口、长 ticket、失败重试、设置页和语言浮层；
Linux/macOS CI 有对应结果；无 sendmer 私有类型进入桌面代码。

#### C11.1：核心可靠性

2026-10-08 本机测试隔离范围：普通跨进程发送测试绑定 `127.0.0.1:0`，只在 ticket 中携带
直连地址。需要发送端重启的测试保留固定地址。默认输出目录测试使用子进程工作目录，不修改
测试进程的全局工作目录。取消等待同时观察任务失败，准入拒绝子进程有独立的 30 秒退出界限。
取消与准入测试不再附带无关的 1 秒元数据超时；发送端重启测试使用 5 秒连接时限和
0.5 秒下载空闲时限。前者避免并行测试在真正中断前因握手预算过短失败，后者仍触发中断重试。
验收运行默认并行的完整 workspace 测试，保留取消、缓存、事件终态和数据完整性断言。
回退只涉及本机测试辅助代码，不改变用户的网络默认值、传输协议或 CLI 参数。
隐私日志断言在独立测试子进程中运行，并保留 30 秒退出界限；这隔离了并行测试共享的 tracing
callsite 缓存，仍要求日志包含安全事件类别且不包含失败载荷。

- 为 sender `SendHandle::cancel`、session lifetime、`max_receivers` 和 receiver cancellation
  保留真实跨进程测试，验证旧 ticket 失效、名额释放、单一终态和资源关闭顺序。
- 为临时 store 与持久接收缓存覆盖失败、取消、重启恢复、成功导出清理、prune 保留活动/损坏/
  未来 schema 条目等场景；输出目录冲突时目标内容保持不变。
- 将重试、连接、元数据和下载空闲超时限制在有界范围；失败信息使用结构化错误码，不以底层
  文本作为分支条件。
- 任何 relay-only 或弱网测试必须显式设置 `SENDMER_RELAY_SMOKE=1` 或
  `SENDMER_WEAK_NETWORK_SMOKE=1`；没有可达服务时保留 ignored 状态，不伪造通过。

出口条件：正常、失败、取消和过期路径均有日志或测试证据；staging、sender 临时目录和文件
句柄在失败后清理；无可复现问题时只提交测试/文档改进，不为了凑版本引入语义变化。

2026-11-22 P1/P2 核心可靠性收尾：

- sender provider 事件循环在进度跟踪任务达到并发上限时丢弃诊断更新，不再等待信号量，连接关闭、限速响应和 sender shutdown 保持可处理。
- 接收端限制 legacy Collection 元数据条目数和字节数，所有 payload 总量使用 checked sum；发送端导入完成后再次核对文件数和 payload 大小，覆盖源文件变化造成的限额 TOCTOU。
- retry backoff 使用饱和乘法并限制为 30 秒；manifest 增加 payload 总量检查、Windows 设备名检查、POSIX mode 边界和旧 Collection 的 Windows 路径兼容检查。
- 持久缓存拒绝小于 1 秒的 TTL，增加 64 GiB 硬上限和 512 MiB 可用空间检查，并用 root 排他锁协调 prune、成功清理和新 receive，避免删除新会话条目。
- 进度事件拒绝非有限速率和超过总量的偏移，CLI 返回 `ExitCode` 以保证终端 raw mode 任务可以正常析构。

本批本机验证通过 191 个核心库测试、5 个二进制测试、29 个 CLI 测试和 3 个帮助测试。relay
及弱网 smoke 仍按环境变量保持 ignored，不把未执行的外部网络验收写成通过。

同日使用 `SENDMER_WEAK_NETWORK_SMOKE=1` 执行本地 UDP 的 `local_udp_weak_network_baseline`
和 `local_udp_latency_and_combined` ignored 用例。两项均通过，单文件和 TM1 目录的最终 BLAKE3
均为 `696629d7b9e50215bf202da7e15c1558ba7b890aef43137eefa21312db681b71`。断网恢复首包约
276–1354 ms，组合故障完成约 16.5–18.0 s，主动重试用例记录 4 次应用层重试，并确认恢复后
请求读取的 payload 少于完整载荷。relay smoke 仍需要外部可达 relay，因此继续保持 ignored。

同日再次审查后补充以下修复。接收缓存的 preserve、prune 和成功删除统一按 root 到 entry 的
锁顺序执行，避免反向等待。接收端在存储关闭超时后保留无缓存临时目录。sender 进度回调纳入
可回收任务集合，关闭后不再更新已结束会话。TM1 解码拒绝编码后的 `.`、`..` 和非普通路径
组件，并检查输出父目录、符号链接和大小写碰撞。CLI JSON emitter 支持多个会话，Broken pipe
只处理一次，普通 stdout 管道关闭时会先取消 sender。MSRV CI 增加 integration tests，另加无默认
feature 的编译检查。

后续修复增加了传输中的缓存容量检查。每个下载进度和完成事件都会重新检查缓存硬上限与磁盘
余量。发送端在导入前打开源文件句柄，并核对扫描时的大小、修改时间和 Unix 文件身份，再通过
句柄流式导入。接收和发送准备阶段在打开网络或存储前检查取消状态，准备完成后发现取消会走有序
清理。相关回归已纳入 workspace 测试。

截至 2026-09-02，`tests/cli.rs` 已补充公开 `receive_with_cancellation` 的真实 sender/receiver
回归：等待 payload 已落盘的进度后发出取消，确认返回错误、事件只包含一个 `cancelled` 终态、
持久缓存保留已验证数据、输出目录没有半导出，并通过缓存 prune 证明 entry 锁已释放。该切片
使用本地禁用 relay 的 headless 传输，不替代真实 relay 或弱网 smoke；C11.1 其他取消、过期、
重试和资源清理场景继续按出口条件推进。

同日再补 CLI `--session-lifetime-seconds` 的跨进程回归：sender 在固定生命周期到期后正常退出，
JSON Lines 只保留一个不可重试的 `Timeout` 终态，JSON 模式的人类接收命令仍写入 stderr，并在
隔离临时目录中确认 sender store 已清理。该测试同样使用本地禁用 relay 的 headless 运行。

随后补充 CLI `--max-receivers 1` 的跨进程回归：首个 receiver 在实际 payload 进度期间占用名额，
第二个 receiver 被 provider 拒绝并收到可重试的结构化 `TransferInterrupted` 元数据失败；首个
receiver 完成并释放连接后，第三个 receiver 使用同一 ticket 成功导出。该测试确认超限请求不写入
部分目标文件，并覆盖名额释放而不依赖底层错误文本分支。

本阶段再补公开 `SendHandle::cancel` 的跨进程回归：测试进程通过 library API 启动 sender，外部
CLI receiver 在实际 payload 传输期间建立连接并取得进度，随后调用 `cancel`。receiver 进程以
可重试的 `ConnectionFailed` 或 `TransferInterrupted` 失败终态退出，事件序号和单一终态保持有效，
输出目录没有半导出文件；sender 取消返回成功，资源关闭由既有生命周期 API 完成。该测试使用
本地禁用 relay 和固定 loopback 地址，不替代真实 relay 或弱网 smoke。

2026-10-14 执行范围：接收端导出期间取消的 staging 清理。

- 负责组件：接收上下文保留当前导出 staging 的所有权；legacy Collection V0 和 TM1 导出
  future 被取消后，仍在 blob store 关闭、后台导出写入停止后清理该目录。
- 验收条件：在真实 store 的导出等待点取消，最终目标保持不存在，接收返回前不遗留 staging；
  普通导出失败、目标冲突和成功路径继续通过，持久缓存按原规则保留或移除。
- 接口边界：不新增公开 API、CLI 参数、事件字段或缓存格式；单一终态、no-replace 提交和
  隐私诊断规则不变。只跟踪本次接收创建的 staging，不扫描或删除其他接收会话的目录。
- 验证：先保留修复前失败的最小回归，再执行第 8 节检查和默认并行 workspace 测试。
  跨平台结果以原生 CI 为准；relay 与弱网 smoke 仍按 opt-in 规则执行。
- 回退边界：内部 staging 所有权、回归测试和本段记录可独立回退；本批不创建版本标签。

本机验收（Linux、Rust `1.91.0`）：修复前的默认并行 workspace 测试通过，未重现
2026-10-08 记录的无 payload 进度问题。新增两个真实 FsStore 回归在导出首次等待时取消；
暂时移除两处 staging 登记后，两项测试均因 staging 残留失败，恢复修复后通过，并确认
缓存 payload 内容保留。修复后的默认并行测试通过：库 164 项、二进制 5 项、CLI 27 项、
帮助 3 项；format、严格 Clippy、bins check、rustdoc 和 doc-test 检查均通过。
本次未执行 relay/弱网 smoke，两个 opt-in 用例仍为 ignored；Windows/macOS 的本次原生
结果待 CI 回读，不将本机结果扩大为全平台验收或 C11.1 整批完成。

2026-10-14 后续范围：相对输出目录的跨进程接收回归。

- 复现：CLI 在隔离工作目录中使用 `--output-dir relative-output`，legacy 和 TM1 均完成下载，
  随后以 `Filesystem / Exporting` 失败；底层 FsStore 拒绝相对导出目标。
- 负责组件：`resolve_output_dir` 在接收开始时将显式相对路径解析为绝对路径，保留绝对路径
  和默认当前目录的行为。使用标准库路径解析，不要求目录已存在，不提前创建目录或解析符号链接。
- 验收：真实 CLI sender/receiver 子进程覆盖旧格式文件和 TM1 嵌套目录；确认 payload 内容、
  有序单一完成终态和无 staging 残留。测试只设置子进程工作目录，不修改测试进程的全局目录。
- 边界：不新增公开 API 或 CLI 参数，不改变远端逻辑路径校验、冲突保护、缓存和取消规则；
  仍按第 8 节运行默认并行测试及 MSRV/stable 检查，本批不创建新版本标签。

本机验收（Linux）：两项 CLI 回归在修复前均因导出相对目标失败，修复后正常导出，内容、
事件终态和 staging 清理断言通过。Rust `1.91.0` 与 stable `1.99.0` 的默认并行 workspace
测试各通过 201 项（库 164、二进制 5、CLI 29、帮助 3）；两套严格 Clippy、format、MSRV
bins check、rustdoc 和 doc-test 检查通过。测试使用有界连接、元数据及下载空闲预算。
relay/弱网 smoke 仍未启用；本次原生矩阵结果以
[PR #1](https://github.com/bruceblink/sendmer/pull/1) 对应提交的 workflow 记录为准。

#### C11.2：可观测性与 API 评审

- 为 `TransferEventEnvelope` 固定 `schema_version`、`session_id`、严格递增 `sequence`、阶段、
  终态互斥和安全错误字段；未知 schema、重复序号和序号缺口必须安全失败。
- 验证 `--json-events` 只向 stdout 输出事件，日志和人类可读文本向 stderr 输出；事件和历史
  不得包含敏感信息。
- 公开 API 变化必须同时更新 rustdoc、示例、fixture、迁移说明和桌面适配清单；若没有明确用户
  场景，不新增动态限速、接收端限速或缓存内部管理 API。

2026-10-08 执行范围：补齐事件流的会话角色一致性校验。

- 负责组件：`TransferEventStreamValidator` 以首条 `Started` 的 `role` 为本会话固定角色；
  后续事件角色不同即返回 `RoleChanged`，保留首次错误并拒绝后续输入。
- 验收条件：发送方和接收方角色变化均被拒绝，包括 progress、file names 和三种终态；
  同一角色的合法事件继续通过，真实 CLI 事件流角色固定，拒绝信息不复制事件载荷。
- 接口边界：新增 `TransferEventStreamError::RoleChanged`；JSON schema 仍为 `1`，不新增 wire
  字段。穷举匹配该错误枚举的消费者需要增加分支；迁移说明、fixture、示例和桌面适配清单
  必须同步。核心正式版本发布后，桌面适配器再使用该检查。
- 验证命令：第 8 节的 formatting、Clippy、workspace 测试和 build/check；另运行 rustdoc、
  公开事件 fixture 与 MSRV `1.91` 检查。UI 验收与外部服务集成不适用。
- 回退边界：本批代码、测试和说明可作为一个独立提交回退；不修改 ticket、缓存或传输协议。

截至 2026-09-04，sendmer 已完成 C11.2 的事件输出切片：`TransferEventEnvelope` 只接受当前
`schema_version = 1`，未知版本在反序列化与 JSON 序列化阶段直接失败；信封和载荷中的未知可选
字段仍保持兼容并被忽略。`file_names` 仅允许相对逻辑路径，绝对路径、路径遍历（path traversal）、
反斜杠和 Windows 驱动器限定名称（drive-qualified path）会在发射、反序列化或序列化前拒绝，
错误信息不包含原始路径。CLI `--json-events` 在写入 stdout 前使用
`TransferEventStreamValidator` 校验 schema、会话、序号和终态；无效事件只写入 stderr，不能污染
JSONL 管道。`transfer_event_unknown_schema.json`、
路径隐私回归和 stdout 边界测试均已加入。AlterSendmer 仍按已发布 `sendmer 0.10.0` 运行，本批次
不改变桌面依赖版本；待核心版本发布后再将桌面适配器切换到该 validator。

截至 2026-09-05，sendmer 已完成 C11.2 的诊断日志隐私切片：sender、receiver、缓存和 CLI 的
tracing 日志不再回显源/目标路径、临时目录、底层连接错误或导出错误详情；失败日志保留结构化
错误码、阶段、可重试属性和尝试次数等稳定字段，事件与函数返回值的既有错误语义不变。导入、
下载和 `GetError` 日志只记录进度或错误类别，便于排障而不复制敏感上下文；新增生命周期日志
回归，确认失败事件载荷不会进入诊断输出。

出口条件：接口 fixture、文档示例和 API 使用清单在 stable、MSRV 和 `--all-features` 下
通过；发现破坏性变化时停止发布决策，先制定迁移路径。

#### R11.1：发布可复现性

2026-10-14 CI 维护：workflow `38055295590` 的六个 nightly matrix job 均在编译
`iroh-blobs 0.103.1` 时触发 rustc 内部错误；同一提交的 stable、beta、lint 和 MSRV 检查通过。
nightly 暂时固定为 `nightly-2026-10-09`（rustc `a30aa9064`），依据是 workflow
[`37933637953`](https://github.com/bruceblink/sendmer/actions/runs/37933637953) 中六个 nightly
job 的成功记录。stable、beta 和平台矩阵继续保留；只有当前 nightly 再次通过完整平台矩阵后
才移除此 pin，不使用 `continue-on-error` 隐藏失败。workflow 本地使用 actionlint `1.7.12`
检查；本批不修改 release workflow 或创建新 tag。

PR 首轮 workflow `38552579526` 的 MSRV 和已完成的平台测试通过，但 Rust `1.99.0` 的
Clippy 拒绝新增测试中的手写空 waker（`manual_noop_waker`）。测试已改为标准库
`Waker::noop()`；本机 Rust `1.91.0` 的两个导出取消回归及 Rust `1.99.0` 严格 Clippy
通过。后续提交继续同时验证 MSRV 和当前 stable，不以单一工具链结果替代另一项检查。
修正后的提交 `c09c7dc` 已通过完整 CI workflow
[`38553327600`](https://github.com/bruceblink/sendmer/actions/runs/38553327600)，包括全部平台/
toolchain matrix job、lint、MSRV、workflow 和安装器检查；相对输出目录后续提交另行验收。

- CI 继续覆盖 Linux x86_64/ARM64、macOS ARM64 和 Windows MSVC/GNU；原生文件名、权限、
  时间戳和窗口结果以对应 runner 的证据为准。
- release workflow 必须从目标 tag checkout，Release 正文由 tag 提交范围生成，并在重跑同一
  tag 时幂等更新；手动 dispatch 也必须让 provenance identity 与实际 workflow ref 一致。
- 每个平台资产必须和 `.sha256`、签名 bundle、SPDX SBOM 与 GitHub provenance 成组；安装器在
  解压前验证 checksum、签名和 provenance，缺少任一信任材料时停止。
- 记录 workflow run、tag commit、Release URL、资产数量和关键资产名称；不把 Node.js action
  弃用提示误判成发布成功或失败。

出口条件：release rehearsal、安装器失败清理、资产格式检查、release notes 格式检查和签名/provenance
校验全部通过；任何一项失败都不创建新 tag。

### 7.4 验收矩阵

| 场景 | 预期结果 | 必须保留的证据 |
| --- | --- | --- |
| legacy Collection V0 | 默认发送/接收、no-replace 和旧历史兼容 | 核心回归、桌面 adapter 测试 |
| TM1 清单 | 空目录和支持的元数据在 staging 完成校验后一次性导出 | 跨平台文件系统测试、失败无半导出日志 |
| 会话过期与主动撤销 | `Expired`、`Timeout`、取消和普通失败可区分；旧 ticket 失效 | sender/receiver E2E、清理断言 |
| 接收方上限 | 超限连接不能绕过上限；断开后名额释放 | 并发 fixture、稳定错误码 |
| 缓存恢复 | 失败/取消可恢复，成功导出后删除已完成条目；未知数据保留 | cache integration test、prune report |
| 事件与诊断 | 序号严格递增、终态唯一、stdout/stderr 分离、敏感字段不出现 | fixture、脱敏测试、诊断样本 |
| 桌面原生体验 | 长 ticket、键盘焦点、最小窗口、高 DPI 和语言浮层不遮挡 | Windows 截图/日志、Linux/macOS CI |
| 发布资产 | 包、checksum、签名、SBOM、provenance、更新清单版本一致 | rehearsal、workflow run、Release 资产清单 |

### 7.5 阶段完成定义

只有同时满足以下条件，才把本阶段标记为完成：

- N11.0 的版本、依赖来源、公开 API 和敏感信息清单已更新，仓库中没有第二份当前开发计划。
- A11.1 的桌面质量改进通过真实窗口和三平台 CI 验收；不需要核心新 API 的事项不得反向扩大
  sendmer 范围。
- C11.1 的可靠性回归覆盖正常、失败、取消、过期、缓存恢复和冲突保护；发现的核心缺陷已按
  独立 `fix:` 批次验证，未发现缺陷时保留测试和未执行项证据。
- C11.2 的事件、错误、诊断和公开 API 约定有 fixture、rustdoc、示例和迁移说明；未知输入仍
  采用安全失败。
- R11.1 的所有发布前检查通过，Release 资产可以由 tag、checksum、签名和 provenance 回读。
- D11.1 已根据实际变更完成版本选择，README、版本矩阵、迁移入口和 Release notes 没有漂移，
  两个仓库工作区均干净并已推送。

### 7.6 弱网传输与附近设备发送计划

**范围和基线**

- sendmer 已按内容哈希和 blob 格式缓存已验证的数据范围。接收端使用同一缓存目录和有效票据，
  可在重启后请求缺失范围。发送端重启的现有测试使用相同节点身份、地址和内容。
  2026-11-21 在 macOS 使用 Rust stable 1.100.0 运行两个本地恢复用例，均通过。
- `tests/weak_network_smoke.rs` 包含本地 UDP 弱网基线，以及需要 relay 的限速和发送端重启测试。
  本地基线的执行结果见下文。真实设备在 Wi-Fi 和热点之间切换仍需实测。
- LocalSend 公开协议 v2.2 提供局域网发现、发现失败时的替代路径，以及发送元数据后由接收方
  确认的流程。LocalSend CLI 支持选设备、手输地址、批量文件和短文本。sendmer 借鉴这些操作，
  文件数据继续通过现有 iroh/QUIC、内容校验和缓存机制传输。
  [LocalSend 项目与 CLI](https://github.com/localsend/localsend#command-line-interface) ·
  [LocalSend v2.2 发现与传输协议](https://github.com/localsend/protocol#3-discovery)

| 顺序 | 负责项目 | 工作 | 完成条件 |
| --- | --- | --- | --- |
| 01 弱网基线 | sendmer | 建立可重复的本地 UDP 故障注入。分别测量双向延迟、抖动、丢包、限速和完全断网。覆盖单文件和 TM1 目录。 | 记录配置、种子、实际丢包与转发计数、传输字节、恢复耗时和最终文件哈希。测试能证明数据确实经过故障注入路径。 |
| 02 重试与续传 | sendmer | 用基线确定连接、元数据和无进度等待的合理时限。按错误类型决定是否重试。每次重连前核对已验证范围。 | 一次断网恢复后传输继续。接收进程重启后只请求缺失范围。重试耗尽时保留可用缓存并返回结构化错误。取消和到期能在测试规定时限内结束。 |
| 03 附近设备与接收确认 | sendmer、AlterSendmer | 核心提供局域网发现、设备身份核验和发送邀请。桌面显示附近设备、文件数量、大小及接收确认。发现受限时用户仍可使用已有票据。 | 两台真实设备在断开外网的局域网中能发现、确认并传输。未确认、拒绝、过期及重复邀请均有明确结果，重复邀请不产生重复输出。 |
| 04 文本与批量文件 | sendmer、AlterSendmer | 首批数据类型为 UTF-8 短文本和链接。批量分享复用清单、校验与接收流程。桌面负责预览和用户主动复制。 | 文本按原字节传输，限制大小，拒绝非法 UTF-8。链接按普通文本展示。带空目录的批次和中断恢复仍通过文件完整性及目标冲突检查。 |
| 05 互通与移动端评估 | sendmer、AlterSendmer | 按真实用户需求评估 LocalSend v2 互通与移动端接入成本。互通须单独验证身份、同意、路径安全和完整性。 | 先记录互通范围、平台约束和与原生续传的差异，再决定是否实现。 |

**第一批验收**

- 拟定实验配置为 150 ms 往返延迟、双向各 3% 丢包、256 KiB/s 链路速率和一次 15 秒全断。
  先独立测量各因素和延迟抖动，再做组合测试。记录无故障对照组，根据基线确定交付指标。
- 验证中断前的已验证范围确实保存。重连后的请求只包含缺失范围，记录重传字节和恢复耗时。
  对比文件哈希和 TM1 目录项。完成前最终目录不可见，已有目标保持原内容。
- 分别验证同一进程重连、接收进程被终止后恢复，以及发送端重启后用有效票据恢复。
  另以两台设备验证 Wi-Fi 与热点之间切换。若切换或发送端重启导致旧票据失效，
  接收端提示用户取得指向相同内容的有效新票据。内容变化时使用对应的新缓存条目。
- 记录获取的故障前后进度、单一终态和缓存清理结果。票据、会话凭据与文本内容不进入日志或
  历史。附近设备的广播只包含发现所需的短期信息，接收决定基于已核验的设备身份。

**本地基线执行记录**

- 2026-11-21 在 macOS arm64 使用 Rust stable 1.100.0。回环 UDP 转发器记录双向包数和字节数。测试使用
  macOS 的 `sandbox-exec` 限制两个 sendmer 进程只能向转发端口发包，避免 iroh 切换路径后绕过故障。
- 使用种子 `21` 生成 1 MiB 载荷。单文件和含空目录的 TM1 目录分别执行无故障对照、下行
  256 KiB/s 限速、双向各 3% 丢包和 15 秒双向断网。丢包位置按方向错开。断网在转发约 512 KiB
  下行 UDP 数据后开始，默认重试参数和主动触发下载重试的参数各测一次。主动重试用例设置
  最多 20 次下载尝试、3 s 连接超时和 2 s 下载空闲超时。每次重试前等待 500 ms 乘以已尝试次数。

| 用例 | 单文件 | TM1 目录 |
| --- | --- | --- |
| 无故障 | 0.108 s 完成 | 0.102 s 完成 |
| 下行限速 256 KiB/s | 5.529 s 完成 | 5.569 s 完成 |
| 双向丢包 | 下行丢 24/798 包，上行丢 11/371 包，1.131 s 完成 | 下行丢 24/805 包，上行丢 10/351 包，1.113 s 完成 |
| 断网 15 s，默认重试参数 | 恢复后下行 571468 字节，应用层重试 0 次 | 恢复后下行 571772 字节，应用层重试 0 次 |
| 断网 15 s，主动触发重试 | 恢复后下行 580735 字节，应用层重试 4 次 | 恢复后下行 597600 字节，应用层重试 4 次 |

- 断网结束后，默认参数下约 1.32–1.36 s 恢复转发，主动重试用例约 1.04–1.05 s 恢复转发。
  恢复后的下行计数包含加密和协议开销，均小于 1 MiB 完整载荷的 75%。这表明接收端复用了
  断网前已收到的数据。逐次请求的具体数据范围未在 UDP 转发器上测量。
- 十组均通过。接收进度未回退，事件只有一个终态。恢复前输出目录为空，完成后清理接收缓存，
  TM1 空子目录保留。所有载荷的 BLAKE3 为
  `696629d7b9e50215bf202da7e15c1558ba7b890aef43137eefa21312db681b71`。

**本地延迟、抖动和组合故障**

- 执行环境、载荷、种子和重试参数沿用上面的记录。固定延迟为上下行各 75 ms。
  抖动按 50、75、100、75 ms 的序列给每个包设置单程延迟，两个方向错开序列位置。
- 组合用例在抖动基础上同时开启下行 256 KiB/s 限速和双向各 3% 丢包。下行已转发约 512 KiB
  时，丢弃队列中的包并停止转发 15 s。恢复后继续限速、丢包和抖动。丢包比例以断网时段外
  进入转发器的包为分母。
- 首包和完成耗时均从断网结束开始计时。首包指任一方向恢复转发的首个 UDP 包。完成指接收端
  发出 `Completed` 事件。UDP 字节包含 QUIC 重传和协议开销。应用层重试的续传依据为
  iroh-blobs 成功请求读取的载荷字节数。

| 用例 | 单文件 | TM1 目录 |
| --- | --- | --- |
| 固定 150 ms 往返延迟 | 2.028 s 完成，实测单程排队 75–77 ms | 2.046 s 完成，实测单程排队 75–77 ms |
| 单程 50–100 ms 抖动 | 12.397 s 完成，实测单程排队 50–110 ms | 12.758 s 完成，实测单程排队 50–103 ms |
| 组合故障，默认重试参数 | 0.760 s 恢复首包，14.352 s 完成，应用层重试 0 次 | 1.045 s 恢复首包，22.796 s 完成，应用层重试 0 次 |
| 组合故障，主动触发重试 | 0.598 s 恢复首包，18.126 s 完成，应用层重试 4 次 | 0.802 s 恢复首包，18.090 s 完成，应用层重试 4 次 |

- 组合用例恢复后，下行实际转发 776632–1015700 字节。四组恢复后均继续发生双向丢包，
  下行丢 16–25 包，上行丢 14–21 包。默认参数在原下载请求中完成。
  主动重试时，最终成功的请求分别读取 655360 字节（单文件）和 638976 字节（TM1 目录）。
  两次读取都少于完整载荷的 1 MiB，确认重试复用了已验证数据。
- 八组均通过。每组输出文件的 BLAKE3 与首轮记录一致。接收进度未回退，终态只出现一次，
  断网用例恢复前输出目录为空，成功后清理缓存。TM1 用例同时核对了空子目录。

**R13.1 真实 relay 与弱网验收（2026-11-28）**

- 验收提交为 `9e560223d67c057f3a3db89c982311c1bf0810b4`，环境为 macOS arm64、Rust stable
  `1.100.0`。relay 测试使用 `SENDMER_RELAY_SMOKE=1` 和 `IROH_FORCE_STAGING_RELAYS=1`，
  未设置自定义 relay URL，使用 iroh 默认 staging relay。
- `relay_only_ticket_round_trips_a_file` 通过，耗时 5.83 s。relay-only ticket 含 relay 地址且不含
  IP 地址，接收文件内容与发送数据一致。
- `throttled_relay_transfer_recovers_after_sender_restart` 通过，耗时 25.82 s。发送端中断后使用
  相同节点身份和地址重启，接收端完成恢复，测试校验 ticket identity、终态和文件内容。
- 本地 UDP 弱网基线的单文件与 TM1 目录全部通过。种子为 `21`，BLAKE3 为
  `696629d7b9e50215bf202da7e15c1558ba7b890aef43137eefa21312db681b71`。限速、丢包、15 秒断网和
  主动重试均完成，断网主动重试记录 4 次应用层重试。
- 本地 UDP 延迟与组合故障的单文件与 TM1 目录全部通过。组合故障包含 75 ms 单程延迟、抖动、
  256 KiB/s 限速、双向 3% 丢包和 15 秒断网。单文件组合主动重试在断网后 687 ms 恢复首包、
  17.464 s 完成，成功请求读取 655360 字节。TM1 目录组合主动重试在断网后 628 ms 恢复首包、
  16.806 s 完成，成功请求读取 671744 字节。
- 本轮真实 relay 和本地故障注入均通过。真实两台设备、Wi-Fi 与热点切换、Windows 原生弱网和
  断电持久性仍待后续验收。

**R13.1 外部环境验收边界（2026-11-28）**

- 当前验收主机为 macOS arm64。Windows 原生弱网实验性 CI 已运行，但 iroh 绕过用户态转发器，
  只转发约 10 KiB 后无法完成 payload，作业已撤回。现有 Windows 通用矩阵继续验证 MSVC/GNU
  编译、Clippy 和通用测试。
- 当前环境没有第二台可控设备，也没有可控的 Wi-Fi 与热点切换链路。两台设备传输和网络切换
  需要两台设备、同一局域网、热点链路、时间同步和可回收的测试文件目录。
- 断电持久性不能用进程强杀替代。现有接收进程强杀、发送方重启、快照损坏和缓存恢复测试已经
  通过，但真实断电仍需要可安全恢复的实体或虚拟存储环境，并且要记录断电前后的文件系统和
  存储设备信息。
- 这三项保持“未执行”，不影响已通过的 relay-only、relay 重启恢复和本地 UDP 故障注入结果。
  下一次外部验收应补充 Windows 原生 runner、两台设备网络记录、切换时间点、传输哈希、恢复
  请求范围和断电恢复后的缓存清理结果。

Windows 原生弱网验收步骤已固定在 `DEVELOPMENT.md`。有 Windows 设备时，使用 PowerShell 设置
`SENDMER_WEAK_NETWORK_SMOKE=1` 后依次运行 `local_udp_weak_network_baseline` 和
`local_udp_latency_and_combined`。需要真实 relay 时再设置 `SENDMER_RELAY_SMOKE=1`，运行
relay-only round-trip 和发送方重启恢复。记录提交版本、Windows/Rust/toolchain、种子、链路参数、
转发字节、丢包、断网丢弃、恢复首包、完成时间、重试次数、最终 BLAKE3 和缓存清理结果。
Windows PowerShell 步骤已写入 `DEVELOPMENT.md`，当前保留为待重新启用的实验性入口。上次
`windows-latest` 运行安装和删除 Firewall 规则成功，但 payload 仍只转发约 10 KiB，随后失败。
在形成可靠的 Windows 网络隔离方案前，不把该结果标记为通过。该验收暂时绕过，不阻塞 P13.1
计时和性能工作。该验收不能替代 Wi-Fi/热点切换、
两台设备传输或断电持久性。

Windows 验收用例已经编号为 W1 至 W4，详细条件、检查项和通过条件见 `DEVELOPMENT.md`。
Windows 条件暂未满足时，W1-Control、W2-RateLoss、W3-Outage 和 W4-Combined 保留为后续
手工验收项，不阻塞 P13.1 的恢复性能工作。

**验证命令与回退**

```bash
cargo +stable fmt --all -- --check
cargo +stable clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo +stable build --locked --workspace --all-features
cargo +stable test --locked --workspace --all-features --bins --tests --examples
cargo +stable test --locked --test cli persistent_receive_cache_recovers_after
SENDMER_WEAK_NETWORK_SMOKE=1 cargo +stable test --locked --test weak_network_smoke local_udp_weak_network_baseline -- --ignored --nocapture
SENDMER_WEAK_NETWORK_SMOKE=1 cargo +stable test --locked --test weak_network_smoke local_udp_latency_and_combined -- --ignored --nocapture
SENDMER_WEAK_NETWORK_SMOKE=1 cargo +stable test --locked --test weak_network_smoke throttled_relay_transfer_recovers_after_sender_restart -- --ignored
```

本地基线命令适用于带有 `/usr/bin/sandbox-exec` 的 macOS。最后一个命令需要可达的 iroh
relay。局域网发现和桌面交互进入第 03 批后做真实窗口验收。

第 01、02 批沿用现有票据、事件和缓存格式。第 03、04 批对不同版本端点进行能力核对，保持
票据入口可用。每个可验收批次独立提交。发布前可回退对应提交。发布后使用新修复版本，保留
旧版本、旧票据和已有缓存的兼容路径。核心版本先发布，桌面端随后接入并重新验收。

## 8. 质量验收与发布顺序

每个 sendmer 功能或修复提交前至少执行：

```text
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-features --bins --tests --examples
cargo check --workspace --all-features --bins
```

涉及公开 API 时增加 `cargo doc --locked --workspace --all-features --no-deps`、rustdoc 示例和
接口 fixture；涉及 CLI、安装器或 workflow 时增加参数测试、actionlint、安装器测试和
release rehearsal。桌面变更还必须有真实窗口或原生 runner 证据。版本 tag 只能指向这些检查全部
通过的提交。

跨项目发布顺序固定为：

1. 在 sendmer 完成功能、测试、文档和版本提交，按实际改动确定版本号。
2. 核心版本变更先发布 crate 与 GitHub Release，并确认 crates.io 可解析该版本。
3. AlterSendmer 只能使用正式 registry 版本，完成适配、跨项目回归、三平台 CI 和原生验收。
4. 发布 AlterSendmer，并回读 tag、Release、资产和两仓库版本矩阵。
5. 任一测试、原生验收、签名、远端或发布步骤失败时停止，不创建或推送未验证 tag。

每个已完成小功能使用单一范围的 Conventional Commit（`feat:`、`fix:`、`test:`、`docs:`、
`chore:` 等），测试通过后立即推送当前分支。未完成批次保留在本文件的“进行中”状态，不用
额外计划文件掩盖未完成项。

## 9. 风险、回退和延期边界

| 风险 | 识别信号 | 处理方式 |
| --- | --- | --- |
| registry 依赖漂移 | `Cargo.lock` source 不是 crates.io，或出现 path/Git revision | 停止桌面批次，恢复正式版本依赖并重新运行 locked 检查 |
| 事件/错误语义被 UI 猜测 | 代码按 `message`、ticket 是否可连通或底层连接 ID 分支 | 退回公开状态、错误码和序号；补 fixture 后再合并 |
| 跨平台文件系统差异 | Windows、Linux、macOS 结果不一致 | 保留平台特定证据；必要时拆分修复，禁止用单机结果覆盖其他平台 |
| relay/弱网环境不可用 | opt-in smoke 无可达 relay | 标记“未执行”，保留命令和前置条件，不修改通过结论 |
| 发布证明失败 | checksum、签名、SBOM、provenance 或 identity 校验失败 | 不创建新 tag；修复 workflow 后从同一版本重新 rehearsal |
| 范围膨胀 | 出现账号、云端存储、daemon 或新控制面需求 | 退回产品评审；除非另立产品方案，不进入一次性传输主线 |

回退原则：未打 tag 的批次可以独立回退；已发布版本只通过新的修复版本纠正，不重写已发布
tag、版本化接口说明或用户已有目标文件。

以下方向继续延期，除非先完成独立产品和安全设计：后台 daemon、跨设备同步、账号/多租户、
云端文件托管、自建 relay 运维、接收端下载限速、每个接收方独立配额、运行中动态调速、符号
链接传输以及 ACL/owner/security descriptor 等超出 TM1 v1 的文件系统语义。

## 10. 文档维护规则

- 本文件是架构、稳定接口约定、版本矩阵、当前批次和未来路线的唯一主线来源。
- `README.md` 与 `README_ZH.md` 只保留用户操作、公开 API 和边界；`DEVELOPMENT.md` 只保留贡献、
  本地检查和发布流程。
- `V0_8_MIGRATION.md`、`V0_10_MANIFEST_DESIGN.md`、`V0_10_SESSION_LIFETIME_DESIGN.md`、
  `V0_10_SCALE_BENCHMARK.md`、`V0_10_RELEASE_PROVENANCE.md` 和历史 Release Notes 是版本化技术
  资料，不承担当前计划，也不复制本文件的未来路线。
- 不再新增第二份长期计划或按功能拆分的长期计划；复杂功能先在本文件冻结
  责任边界、输入输出、失败行为和验收证据，再在代码与提交中记录实施细节。
- 每次 sendmer 或 AlterSendmer 发布后同步更新第 2、5、7 节，核对依赖版本、tag、Release 和
  剩余延期项；旧执行记录只通过 Git 历史追溯。
