# 核心简化、恢复与性能研究历史

> 历史快照，仅供追溯，不是当前执行指令。
> 来源：main 4e945767595e5347fd8662012b8b8abaefeff946 的 docs/MAINLINE.md 第 96–472 行。
> [当前主线索引](../../MAINLINE.md) · [历史索引](../90-history-index.md)

---


## 1. 术语表与命名约定

| 规范名称 | English / 缩写 | 职责边界 | 不代表什么 |
| --- | --- | --- | --- |
| 核心传输层 | sendmer Core | 提供 Rust crate、CLI、ticket、点对点传输、重试、限速和资源清理 | 不负责桌面 UI、账号或云端文件托管 |
| 桌面客户端 | AlterSendmer Desktop | 通过正式发布的 sendmer API 提供 GPUI 交互、配置、历史和平台集成 | 不复制协议、缓存数据库或限速器 |
| 传输票据 | Ticket | 允许接收方连接并请求内容的 bearer capability | 不是账号、长期授权或云端分享链接 |
| 传输会话 | Transfer Session | 一次 send 或 receive 的应用层生命周期 | 不是单条 QUIC 连接或 provider request |
| 事件信封 | Event Envelope | 承载 schema 版本、会话标识、顺序、阶段和事件载荷 | 不参与控制流，也不替代函数返回值 |
| 结构化错误 | Transfer Error | 提供稳定错误码、失败阶段、可重试属性和安全摘要 | 不是本地化文案或完整内部错误链 |
| 原子导出 | Atomic Export | 完整下载后从 staging 以 no-replace 方式提交最终根 | 不是覆盖、合并或自动重命名已有目标 |
| 上传速率上限 | Upload Rate Limit | 一个 sender 对所有接收方共享的 payload bytes/s 上限 | 不是每个 peer 的独立配额或精确线路 QoS |
| 持久接收缓存 | Persistent Receive Cache | 在多个 receive 进程间复用 iroh 已验证的数据范围 | 不是最终下载目录、云存储或跨设备同步 |
| 缓存排他锁 | Cache Lock | receive 进程对单个缓存条目的跨进程排他占用 | 不是网络会话、ticket 有效期或永久所有权 |

本文、README、代码注释和 AlterSendmer 文档统一使用这些名称。标准协议名 `QUIC`、`TLS`、
`JSON Lines` 和 `SHA-256` 保留标准大小写。

## 1.1 2026-11-26 简化实施基线

本批次冻结新增协议能力，优先降低核心库和桌面客户端的维护成本。核心代码已按职责拆分为
`transport`、`transfer`、`manifest`、`recovery`、`filesystem` 和 `events` 六个边界。
`sender`、`receiver`、`progress` 和接收缓存目录是这些边界在 Rust crate 内的实现目录。

已完成的结构调整包括：

- 事件模型、顺序校验和进度发射拆分为独立文件。
- TM1 manifest 模型、路径编码和校验拆分为独立文件。
- 接收缓存的 manifest、Lease、锁、容量检查和过期清理拆分为独立文件。
- sender 和 receiver 的准备、导入、下载、重试、导出和终态处理拆分为独立文件。
- iroh endpoint 入口移入 `core/transport`。
- staging、路径安全、目标冲突和原子提交移入 `core/filesystem`。
- 新增 `RecoverySnapshot`，只记录会话角色、会话标识、已验证范围、处理字节和终态。
- 新增 `send_handle(path, options)` 和 `receive(ticket, options)` 作为主要库入口。
  事件、取消和资源上限入口保留一个兼容周期。

当前代码和函数大小验收覆盖源码、测试和安装脚本。

- Rust、Shell 和 PowerShell 代码文件均不超过 600 行。
- 单个函数均不超过 120 行，测试函数也必须遵守该限制。
- stable Rust `1.100.0` 下 format、严格 Clippy、workspace tests 和 CLI tests 通过。
- relay 和弱网测试继续使用显式 opt-in。未执行时保持 ignored，不把本地 loopback 结果写成真实 relay 结果。

本次简化前的验收发现 CLI 和弱网测试超过大小限制，且 sender 和 receiver 通过 `include!`
共享作用域。C12.1 已拆分超限测试并增加大小门禁；C12.2 已将目标模块改为真实 Rust 子模块，
使用明确的内部接口约束依赖方向。

`AlterSendmer v0.8.0` 已完成迁移，使用 crates.io 的固定版本 `sendmer = "=0.13.0"`，不再依赖
`sendmer::core::*`。兼容入口继续保留一个发布周期。AlterSendmer 是与 sendmer 同步维护的正式
下游客户端；已停止维护的是独立项目 AlterSendme。桌面端的 UI 状态、历史、偏好和更新逻辑继续
由 AlterSendmer 持有，缓存布局、导出提交和恢复范围由 sendmer Core 持有。

## 1.2 2026-11-26 代码审查后的后续计划

本计划以 `main` 为唯一开发分支。分支收敛提交为 `da6c14c`，远端已删除功能分支。当前代码审查
保留以下核心能力：iroh 传输、文件和目录发送、BLAKE3 校验、原子导出、目标冲突拒绝、基本重试、
基本取消和基本进度事件。新增协议能力暂缓，后续工作只降低耦合、收敛接口和补齐已有能力的验收证据。

审查确认的维护问题如下：

- 事件校验器检查序号和终态，但没有集中校验阶段转换。
- `RecoverySnapshot` 只有数据结构和单元测试，没有接入接收缓存的实际读写流程。
- `core` 仍公开多个内部模块，兼容入口和 `SendResult` 内部字段继续扩大公共 API。
- sender 和 receiver 的文件拆分没有形成真实模块边界。
- 默认 feature 仍启用 clipboard，更新检查实现位于核心模块，增加了默认构建的维护范围。
- 安装器仍接受 macOS `x86_64`，与 ARM64-only 发布矩阵不一致。
- CLI 测试和弱网测试超过文件或函数大小限制。

| 阶段 | 负责范围 | 主要工作 | 通过条件 | 回滚边界 |
| --- | --- | --- | --- | --- |
| C12.1 平台与大小约束 | sendmer | 拒绝 macOS Intel 安装目标；拆分超限测试；增加文件和函数大小检查 | 安装器测试覆盖 ARM64 成功和 Intel 拒绝；所有代码文件不超过 600 行；所有函数不超过 120 行 | 只回退安装器、测试和检查脚本 |
| C12.2 模块边界 | sendmer | 将 `sender`、`receiver` 和测试从 `include!` 改为真实子模块 | 模块只通过明确接口交互，严格 Clippy 和 workspace 测试通过 | 每个模块拆分保持独立提交 |
| C12.3 统一状态机 | sendmer | 定义统一的内部传输状态，集中校验阶段转换和终态 | 非法阶段、重复终态、终态后事件和跨角色事件均有单元测试 | 保留现有事件 schema，先回退内部状态实现 |
| C12.4 恢复流程 | sendmer | 接入 `RecoverySnapshot` 的原子读写、范围校验、TTL 和终态判断 | 中断、重启、发送方重启、过期、旧 schema 和损坏快照测试通过 | 可关闭快照复用，保留已验证缓存数据 |
| C12.5 API 迁移 | sendmer 与 AlterSendmer | 统一 CLI/库公共 API、收紧 core 与 SendResult，迁移桌面客户端 | 核心 API 接口约定、格式、Clippy、测试通过；AlterSendmer v0.8.0 使用 sendmer 0.13.0 且不依赖 core | 兼容入口保留一个发布周期 |
| C12.6 可选功能 | sendmer | 将 clipboard、manifest、JSON Lines、持久恢复、诊断和 updater 移入 feature 或 CLI 层 | 默认构建、`--no-default-features` 和 `--all-features` 均通过，v0.13.0 已发布 | 保留旧 feature 名称，下一版本再移除默认启用 |

**C12.1 本地实施记录（2026-11-26）**：基于 `1312081`，安装器在下载前拒绝 macOS Intel
目标，测试覆盖 ARM64 两种架构名称、Intel 拒绝及原有签名失败。CLI 和弱网测试按职责拆分，
保持现有集成测试入口、断言和 opt-in 条件；真实子模块仍属于 C12.2。CI 和 Release Quality Gate
使用语法解析器检查 Rust、Shell、PowerShell 和 Python 文件及命名函数的物理行数。
本地扫描 87 个代码文件、775 个函数，最长分别为 595 和 111 行。

Linux x86_64 / Rust 1.100.0：format、严格 Clippy、无默认 feature 检查、Rustdoc、安装器模拟、
actionlint、发布版本/说明/资产契约演练通过。首次 workspace 测试的限速用例出现接收 endpoint
关闭超时；单独复测通过，完整复跑 250 项通过、2 项按原条件 ignored。未修改核心关闭逻辑或测试
阈值。Linux PowerShell 7.7 模拟失败清理和演练脚本语法通过；原生 macOS/Windows、真实 relay
及 macOS 弱网注入未执行。本地验收证据不替代这些平台的 CI 或真实签名资产安装验证。
C12.1 已通过 PR [#9](https://github.com/bruceblink/sendmer/pull/9) 合入 main（`f60c5e3`）；
[PR CI](https://github.com/bruceblink/sendmer/actions/runs/45747157746) 和
[main CI](https://github.com/bruceblink/sendmer/actions/runs/45747197657) 均成功。未发布新版本。

**C12.2 本地实施记录（2026-11-26）**：基于 main `f60c5e3`，sender 和 receiver 分别迁移为 5 个和
10 个私有实现子模块，保留原有公开重导出；核心测试、CLI 和弱网 fixture 使用真实子模块。
内部依赖显式导入，生产模块的同级导入图无环。迁移范围内的 291 个函数和 127 个测试（含平台条件及
ignored 属性）保留，10 个公开函数签名一致；除测试调用路径调整外函数 token 一致（排除可见性、
注释和格式化尾逗号）。现有 `--test cli`、`--test weak_network_smoke` 及函数名子串过滤保留，
完整测试名称随模块路径改变。filesystem 的两个 `include!` 不在本阶段迁移范围。

Linux x86_64 / Rust 1.100.0：sender 41 项、receiver 52 项单独测试通过；
完整 workspace 250 项通过、2 项按原 opt-in 条件 ignored，CLI 30/30 通过。
严格 Clippy、format、无默认 feature、Rustdoc、doc tests（无示例）、actionlint、安装器模拟及
Release version/notes/assets 契约检查均通过。大小门禁扫描 95 个文件、775 个函数，
最长分别为 595 行和 111 行。macOS 专用弱网 fixture 在 Linux 临时启用模块后编译和 Clippy 通过，
平台条件已恢复；没有执行真实 macOS/Windows、relay 或故障注入，原生平台验证以 CI 为准。
未改变协议、事件 schema、公开 API、依赖或版本号，不实施 C12.3 至 C12.6。

**C12.3 实施记录（2026-11-26）**：基于 main `501c6a0`。C12.2 已通过 PR #10 合并，但
[PR CI](https://github.com/bruceblink/sendmer/actions/runs/45753289801) 和
[main CI](https://github.com/bruceblink/sendmer/actions/runs/45753306798) 的 Windows MSVC/GNU
六个矩阵任务失败，日志定位到两个 Unix 专用测试导入未设置 cfg(unix)。
C12.3 首先独立修复该问题，不改变测试或降低警告标准。

事件发射器和事件流校验器共享内部 EventStreamState，集中维护会话 ID、角色、序号、活动阶段和
互斥终态。发射器在同一会话锁内计算取消/内部失败阶段、校验、分配序号并发射；拒绝无效输入不消耗
序号。消费者保留首次错误并永久拒绝该流。保留 metadata-after-progress、重试失败报告早期阶段、
无进度完成、sender 多接收方共享会话等已有语义；不新增 wire 事件，不改变 schema 1。
公开校验错误枚举新增 InvalidPhase（穷举匹配需要适配），其余公开入口和错误分支保留；
README、迁移指南、fixture 和示例同步更新，AlterSendmer 后续迁移时处理此分支。
本阶段不更改恢复快照、缓存、网络关闭逻辑、依赖或版本。

Linux x86_64 / Rust 1.100.0：完整 workspace 首轮 260 项通过、1 项接收 endpoint 关闭超时、
2 项按原条件 ignored。失败的 send_recv_dir 单独复测通过（2.07 秒）；完整复跑 261 项通过、
2 项 ignored，CLI 30/30。新增 11 项测试覆盖阶段矩阵、终态尾部事件、重试兼容、序号耗尽、
非法阶段 JSONL 和并发竞争。严格 Clippy、format、无默认 feature、Rustdoc、doc tests（0 项）、
大小检查（99 个文件、800 个函数；最大 595/111 行）、actionlint、安装器模拟及发布版本/说明/资产
契约均通过。原生 Windows/macOS 和真实 relay/弱网故障注入不计入本地通过结果。首次关闭超时
根因未确定，未修改阈值或传输逻辑。

**C12.4 实施记录（2026-11-26）**：基于 main `2d00bd2`（C12.3 PR #12 和独立
Windows 修复 PR #11 已合并）。C12.3 PR CI 和合并后 CI 均通过。持久接收缓存条目新增
辅助 RecoverySnapshot 日志 recovery.json，在独占条目锁内校验、原子替换和记录终态。
范围坐标按已验证 hash sequence 及子 blob 尺寸展开；实际缺失范围仍由 iroh store 决定。
旧快照在 TTL、键、角色、schema、区间及终态均有效时与实时 store 校验；不根据快照
跳过任何数据。Failed/Cancelled 可作为恢复摘要，Completed/Expired 不复用。每次接收
使用新事件会话 ID；未知 schema 保留至正常条目清理，损坏快照可重建，关闭快照功能
不关闭既有持久接收缓存。快照同步 I/O 与额外 store 查询的性能开销尚未独立测量。

Linux x86_64 / Rust 1.100.0：新增 8 项恢复单元测试和 1 项 CLI 集成测试，同时扩展既有
失败、取消、接收进程强杀、发送方重启用例。完整 workspace 270 项通过、2 项按原 opt-in
条件 ignored（CLI 31/31），没有修改超时阈值。严格 Clippy、format、无默认 feature、
Rustdoc、doc tests（0 项）、大小检查及其自测、actionlint、安装器模拟和 Release
version/notes/assets 契约均通过。大小门禁扫描 103 个文件、834 个函数，最大 595/115 行。
真实 relay、弱网故障注入、跨平台断电持久性及性能基准未验证；远端平台验证以 CI 为准。
保留协议、事件 schema、公开签名、依赖和版本；不实施 C12.5/C12.6，不发布新版本。

**C12.5 实施记录（2026-11-26）**：基于 main `74420a4`。C12.4 合并后 Linux ARM64
stable 的进程强杀验收暴露快照与 Store 元数据提交之间的时序差异。接收端在记录实时快照前
等待有界 iroh sync_db 屏障，测试等待实际有效检查点后再中断；保留实际 Store 重开和缺失区间
断言，不以 JSON 代替已验证数据，不声称全量数据已 fsync 或断电持久。独立修复提交可回滚。
core 改为私有模块，crate 根部显式导出领域类型和统一收发、生命周期、事件、配额及缓存 API。
CLI 作为外部消费者使用同一公共契约，进度展示、更新检查和哈希格式化位于二进制私有模块，
不设 cli_support 或内部访问通道。已有参数类型与弃用根级入口保留一个发布周期。
SendResult 的 ticket/hash/size/entry_type 和生命周期方法保留，资源句柄收紧。
新增 3 个 doc tests（1 个正向、2 个编译失败）。此次可见性变更属于 Rust 源码破坏性变更；
协议、ticket 和事件 schema 不变，正式发布需要新的次版本。
Linux x86_64 / Rust 1.100.0：最终全量 270 项通过、2 项 ignored（CLI 31/31），
fmt、严格 Clippy、无默认 feature 检查、Rustdoc、3 项 doc tests、大小门禁通过。
105 个代码文件、836 个函数，最大 595/115 行。未验证真实 relay 或断电持久性。
AlterSendmer 与 sendmer 同步维护。C12.5 和 C12.6 已完成，核心 `v0.13.0` 已发布，
AlterSendmer `v0.8.0` 已迁移到固定的 `sendmer 0.13.0`；旧项目 AlterSendme 不纳入验收。

**C12.6 实施记录（2026-11-26，v0.13.0）**：C12.5 已通过 PR #14 合入 main
（`515c580`），PR CI 20/20 成功。核心 `v0.13.0` 已发布后，AlterSendmer 完成 `v0.8.0`
迁移。CLI 与 AlterSendmer 通过同一 crate-root API。
新增 cli、manifest、persistent-recovery feature，保留 clipboard 名称并依赖 cli。
默认源码构建启用基础 CLI；无默认 feature 的核心构建不直接依赖 clap、console、indicatif、
tracing-subscriber、crossterm、filetime、fs4。CLI 展示、JSONL、诊断和 updater 在二进制层；
TM1 导入导出、持久缓存和快照逻辑按 feature 编译，公开模型及安全验证保留。
禁用能力明确返回错误：禁用缓存不创建或清理存储；不支持的 TM1 不作为 legacy 数据导出。
正式五平台原生和 cross 构建显式启用全部 feature，兼容既有安装用户。
v0.13.0 是包含 Rust 源码、API 和默认 feature 变更的新次版本，不覆盖已发布 v0.12.0。
Linux x86_64 / Rust 1.100.0：三种构建严格 Clippy 通过；最小库 184 项、默认 CLI 237 项、
全功能 270 项测试通过（默认及全功能各 2 项 opt-in ignored）；默认 CLI 19 项、全功能 CLI
31 项通过。实际 v0.12.0 全功能 sender 到 v0.13.0 默认 receiver 的 TM1 拒绝测试通过，
无导出文件。大小门禁 108 个文件、843 个函数，最大 573/115 行。未验证真实 relay、
故障注入或断电持久性。正式 tag 仅在候选 PR/main CI 与发布前门禁验收完成后创建，
签名、SBOM、provenance 和不可变 release 信任策略不变。GitHub Release、crates.io 和五目标资产
已完成回读，macOS 资产只保留 ARM64。

每个阶段都必须先完成对应验收，再提交和推送。涉及公开 API 时同步更新 rustdoc、示例、fixture、
README、README_ZH 和 AlterSendmer 迁移记录。涉及平台安装器或 workflow 时增加 actionlint、安装器
测试和 release rehearsal。外部 relay 不可达时标记为“未执行”，不把本地 loopback 结果写成真实
relay 结果。

建议的最小验证集如下：

```bash
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo check --locked --workspace --no-default-features --bins --tests --examples
cargo test --locked --workspace --all-features --bins --tests --examples
RUSTDOCFLAGS='-D warnings' cargo doc --locked --workspace --all-features --no-deps
bash ./tests/release-version.sh
python3 ./tests/release-notes.py
bash ./tests/release-assets.sh
```

## 1.3 2026-11-28 v0.13.0 之后的研发方向

`sendmer v0.13.0` 和 `AlterSendmer v0.8.0` 已完成核心迁移。后续工作进入稳定性证据、性能边界
和可选适配器评估阶段。新的方向必须复用现有传输、manifest、缓存和原子导出能力，不在核心协议中
复制桌面状态或引入账号、云端存储和后台同步。

| 阶段 | 方向 | 目标 | 验收条件 | 范围边界 |
| --- | --- | --- | --- | --- |
| R13.1 | 真实网络与恢复验收 | 验证 relay、弱网、发送方重启、接收进程重启和缓存过期 | 记录运行环境、故障参数、恢复时间、缺失范围、最终 BLAKE3 和缓存清理结果 | 不修改协议和默认重试参数；服务不可达时记录未执行 |
| P13.1 | 恢复性能与资源边界 | 测量快照检查点、store 查询、缓存占用和大目录导入成本 | 形成 1 MiB、1 GiB、十万文件三个规模档位的基线，报告 CPU、内存、磁盘和耗时 | 不把单机结果写成跨平台结论；不提前增加限额参数 |
| A13.1 | 局域网适配器评估 | 评估发现、设备身份核验和接收确认是否适合作为独立适配器 | 先完成威胁模型、广播字段、用户确认流程和发现失败回退设计 | sendmer Core 继续只处理 ticket 和传输；桌面端负责界面和确认 |
| T13.1 | 文本与批量输入评估 | 复用 TM1 manifest 和现有校验流程支持短文本、链接和批量选择 | 明确字节限制、UTF-8 规则、历史展示、目标冲突和恢复行为 | 不创建第二套传输协议；先完成需求与数据约定 |
| I13.1 | 互通与移动端评估 | 评估 LocalSend 互通和移动端接入成本 | 形成平台能力矩阵、身份确认差异、后台限制和维护成本报告 | 未完成独立安全设计前不进入核心实现 |

优先推进 `R13.1` 和 `P13.1`。它们可以直接验证 v0.13.0 的恢复和资源边界，改动范围集中，回退
只涉及测试、基准和报告。`A13.1`、`T13.1` 和 `I13.1` 先完成设计评估，再决定是否建立新的
代码模块或公开 API。

**P13.1 首轮基线（2026-11-28）**：在 macOS ARM64、Rust 1.100.0 的 release benchmark 中，
使用 `cargo bench --locked --bench share_scale -- --noplot` 测量 sender 导入 setup 时间。
单次迭代、1 MiB 载荷时，单文件为 44.506 ms，16 个文件的目录为 47.655 ms。单次迭代、16 MiB
载荷时，单文件为 85.485 ms，256 个文件的目录为 140.759 ms。数据由 `benches/share_scale.rs`
生成，输入文件使用固定字节模式并在计时前完成写入和同步。结果用于同一设备和同一 toolchain
的回归比较，不代表其他系统或网络环境。

**恢复检查点资源基线（2026-11-28）**：新增 Unix 下的 ignored 基准测试
`recovery_checkpoint_resource_baseline`。它对真实 `FsStore` 和 `RecoveryJournal::checkpoint` 运行
多次检查点，输出检查点耗时、当前进程 CPU 时间、进程最大 RSS、FsStore 目录逻辑字节数、快照目录
逻辑字节数和两者合计。默认使用 1 MiB、8 次迭代；可通过
`SENDMER_BENCH_RECOVERY_BYTES` 和 `SENDMER_BENCH_RECOVERY_ITERATIONS` 调整。

macOS ARM64、Rust 1.100.0 的结果如下：

| 载荷 | 迭代 | 平均检查点 | CPU 时间 | 峰值 RSS | 峰值磁盘逻辑字节 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1 MiB | 8 | 8.084 ms | 4.346 ms | 23.1 MiB | 2,105,630 |
| 16 MiB | 4 | 7.965 ms | 1.317 ms | 38.8 MiB | 17,899,745 |

验证命令如下：

```bash
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
SENDMER_BENCH_RECOVERY_BYTES=1048576 SENDMER_BENCH_RECOVERY_ITERATIONS=8 \
  cargo test --locked --all-features --lib recovery_checkpoint_resource_baseline -- --ignored --nocapture
```

本基准测量进程级 CPU 时间和最大 RSS，磁盘值是目录中文件长度之和，不包含文件系统块分配、缓存
写回时间或真实断电持久性。当前 Unix 实现已验证，Windows 资源采样尚未接入。1 GiB、十万文件、
真实 relay 和跨平台断电持久性仍待后续验收。

恢复流程现在支持环境变量 `SENDMER_BENCH_RECOVERY_TIMINGS=1`。启用后，receiver 会通过
`sendmer::recovery_benchmark` tracing target 分别记录 `local`、`sync_db` 和 `journal` 的微秒耗时。
默认运行不输出这些测量日志。该记录用于拆分恢复检查点成本，不改变超时、重试和快照写入行为。

P13.1 当前完成项包括 sender 规模基线、恢复检查点资源基准和恢复阶段分段计时。恢复检查点基准
已支持通过 `SENDMER_BENCH_RECOVERY_FILES` 与 `SENDMER_BENCH_RECOVERY_FILE_BYTES` 构造多文件
Collection，并保留 `SENDMER_BENCH_RECOVERY_BYTES` 的单 blob 兼容路径。Windows 目标使用
`GetProcessTimes` 和 `GetProcessMemoryInfo` 采集进程 CPU 时间与峰值工作集。资源采样结果只作为
同一系统和工具链的比较数据，不表示系统级内存上限或跨平台结论。

**P13.1 基准补充（2026-12-08）**：macOS ARM64、Rust 1.100.1 的 4 个文件、每个 4 KiB、2 次
检查点演练通过。输出为平均 7.905 ms、进程 CPU 0.809 ms、峰值 RSS 20,725,184 字节、缓存
逻辑字节 280、store 逻辑字节 1,056,768。单 blob 1 MiB、2 次检查点演练也通过，平均 7.940 ms。
1 GiB 单文件、1 次检查点输出平均 7.710 ms、进程 CPU 0.419 ms、峰值 RSS 1,096,237,056 字节、
store 逻辑字节 1,078,992,832。十万文件、每个 1 字节、1 次检查点输出平均 214.212 ms、进程 CPU
204.334 ms、峰值 RSS 67,944,448 字节、store 逻辑字节 5,131,120。这里的检查点耗时不包含发送端
导入或网络传输耗时，逻辑字节统计也不等同于文件系统块分配。
`cargo fmt`、严格 Clippy、全功能测试编译和恢复快照单元测试通过。Windows 目标交叉检查受当前
macOS 主机缺少 MSVC C 编译器和 `ml64.exe` 阻塞，不能作为完整 Windows 编译或运行证据。独立的
`windows-sys 0.61.2` API 检查已通过。Windows 原生采样和跨平台结果核对仍待专用平台执行。

**P13.1 原生资源基准契约修订（2026-12-08）**：在 v0.13.1 开发主线上补齐 Windows 实测入口。
既有多文件检查点 fixture 仅将 payload 大小传入布局，未包括 Collection 元数据子 blob，
因而不能证明其检查点覆盖完整逻辑坐标。修订只影响测试：补齐真实元数据长度，核对
root hash sequence 与全部子 blob 逻辑长度，保留根 TempTag，并在每次检查点后验证
完整提交证明；目录统计遇到读取或元数据错误即失败。生产恢复代码、同步屏障和协议不变。

新基准标识为 `complete-collection-layout-v2`。此前多文件测量保留为历史结果，不直接与
新契约比较。十万文件是十万个逻辑 Collection 条目，payload 内容相同，可发生 blob 去重；
它不是十万个独立 payload 的导入成本或磁盘文件数量基准。计时包含检查点调用及逐次目录
逻辑长度采样，不包含初始导入和 sync_db。RSS 为单独测试进程的生命周期峰值，
Windows 为峰值工作集；磁盘合计为 cache 和 store 各自采样峰值之和，并非分配块数或
精确同时峰值。不以这些值推断网络吞吐、跨平台性能排名或断电持久性。

使用 `python -B scripts/run-recovery-benchmark.py <fresh-output-directory> --profile baseline`
执行 1 MiB 单文件（2 次检查点）、1 GiB 单文件（1 次）和十万 1 字节逻辑文件（1 次）。
`--profile smoke` 仅执行四文件 4 KiB 与 1 MiB 小规模验证。输出目录必须为仓库之外的新目录。
运行器从 Cargo JSON 取得唯一库测试二进制，每个负载独立执行精确的 ignored 测试；
核对实际用例数量、退出状态、负载参数、指标及日志 SHA-256，记录源码提交、树、工具链、
原生 host 与二进制摘要。保留失败报告，不以耗时阈值代替正确性验收。

独立工作流 `.github/workflows/recovery-benchmark.yml` 在 Windows MSVC 原生 runner 执行
三个规模，仅相关 PR 和手动 dispatch 触发，避免每次普通 CI 重跑大规模实验。
Windows 必须以当前候选的实际工件通过为准；编译或其他平台结果不能代替该验收。
本轮不改变发行版本，不进入后续邀请、发现或客户端实现阶段。

**P13.1 Windows 原生采样验收（2026-12-08）**：[PR #19](https://github.com/bruceblink/sendmer/pull/19)
已合并，候选代码树 `8fa6192bb0e5e445213993f5b0ed3ebe8d57fbbe` 与主线一致；
[合并后 CI 47969721731](https://github.com/bruceblink/sendmer/actions/runs/47969721731) 通过。
Windows Server 2025、x86_64 MSVC、Rust 1.100.1 的
[原生基准 CI 47963880827](https://github.com/bruceblink/sendmer/actions/runs/47963880827)
三规模通过，使用 `complete-collection-layout-v2`。1 MiB（2 次）平均 8.040 ms、
峰值工作集 17,186,816 字节；1 GiB（1 次）平均 95.267 ms、峰值工作集 1,088,282,624 字节；
十万同内容逻辑条目（1 次）平均 357.703 ms、峰值工作集 39,481,344 字节。
前两组 CPU 增量采样为 0，第三组为 359.375 ms；短时计数为 0 不代表没有 CPU 开销。
[原始工件 16125880515](https://github.com/bruceblink/sendmer/actions/runs/47963880827/artifacts/16125880515)
ZIP SHA-256 为 `d58d28e4f9693f68f338dc10bb3031342db7bc212cbc37cd9cbd2861f06628ec`，
报告 SHA-256 为 `3e0efda12b615a24e77e6978ebb6a2b2146445f759ad79937fbcbf35df21ddfe`；
构建及三组原始日志的长度和摘要已核对。Windows 原生资源采样切片完成，不作跨平台性能排名。

**R13.1 当前验收（2026-12-08）**：macOS ARM64、Rust 1.100.1 已执行真实 relay 和本机 UDP
弱网用例。`SENDMER_RELAY_SMOKE=1 cargo test --locked --all-features --test relay_smoke -- --ignored`
通过，relay-only Ticket 往返文件成功，运行时间 6.63 秒。`SENDMER_WEAK_NETWORK_SMOKE=1 cargo
test --locked --all-features --test weak_network_smoke throttled_relay_transfer_recovers_after_sender_restart
-- --ignored` 通过，运行时间 25.85 秒。测试确认发送方重启后 Ticket hash 和节点标识保持一致，接收方
完成导出且内容一致。

本机 UDP 基线的 10 个用例通过，包含单文件和 TM1 目录。配置使用 seed `21`、1 MiB 载荷、
双向 3% 丢包、下行 256 KiB/s 限速、固定 75 ms 单向延迟、50–100 ms 抖动和 15 秒双向断网。
所有用例输出相同的 BLAKE3 `696629d7b9e50215bf202da7e15c1558ba7b890aef43137eefa21312db681b71`，
接收缓存完成后为空。基础弱网组运行 86.57 秒，延迟和组合故障组运行 214.96 秒。组合断网用例
均记录恢复后的首个数据包、重试次数、实际转发字节和故障期间丢弃字节。

持久缓存 CLI 回归也已通过。接收进程终止恢复用例运行 13.46 秒，确认已验证范围保留、后续请求
只包含缺失范围、恢复导出和完成后清理。发送方重启恢复用例运行 17.11 秒，确认相同 Ticket hash
和节点标识、进度不回退、恢复导出和缓存清理。过期条目清理用例运行 0.61 秒，损坏、未知 schema
和禁用快照回退用例运行 1.02 秒，均保持已验证 blob 数据可用。

这些结果证明当前测试环境中的 relay 路径、发送方重启恢复、局域网故障注入、内容完整性和缓存
清理流程。Windows 原生资源采样已在 P13.1 完成。真实两台设备的 Wi-Fi/热点切换、跨平台断电
持久性仍待专用环境。下面的独立请求观测补充接收进程重启时的实际缺失范围证据。

**R13.1 缺失范围独立观测切片（2026-12-08）**：此前进程强杀测试通过重开 FsStore 计算
后续应请求的范围，但未核对实际发送端收到的请求。本切片新增
`tests/cli/recovery_ranges.rs`，使用锁定的 iroh-blobs 0.103.1 原生 ProviderMessage，
独立于 sendmer sender 进度遥测。真实 CLI 接收进程提交有效部分检查点后被终止并回收；
先重开持久 Store 获得实际 `GetRequest`，关闭该检查 Store，再启动新的真实 CLI 接收进程。
测试发送端记录实际解码的请求及完成统计。核对 root、Collection metadata 与完整文件不进入
数据缺失请求；将剩余文件的 BAO 范围按已知大小截断末尾 chunk。实际数据请求必须与重开的
Store 所得请求完全一致，发送端完成载荷字节必须等于逻辑总量减去持久已验证字节，且与
范围独立计数一致。metadata probe 单独计数，不将它误记为重传或断点后的缺失数据。
还要求恢复前未提交最终输出、恢复后两个文件逐字节一致、完成缓存删除。

Linux x86_64、Rust 1.99.1、本机回环且 relay disabled：候选连续重复 5/5 通过，
每次逻辑总量 2,162,856 字节，持久已验证 262,299 字节；实际缺失请求和发送端数据载荷
均为 1,900,557 字节。数据请求 BAO/协议非 payload 字节 7,560，重启后的 metadata probe
载荷 1,192 字节、非 payload 字节 480。每次观测两个进程共 4 次 GetRequest
（两次元数据探测、初始完整数据请求和恢复数据请求），三项完整 blob 不进入恢复数据请求。
重复日志 SHA-256 `011a9a887a3d918361f1809b4507322900371a0c1cd984cb57e751ef0fbcb7cb`。
这些数值是单独请求在 iroh-blobs provider 层的计数，不代表加密 UDP 字节或 QUIC 重传。
fixture 使用含两个不同 payload 的 legacy Collection；不声称覆盖任意 TM1 布局、真实 relay
或双设备网络切换。五个发行目标的原生 stable CI 额外运行此精确用例并保留数值输出。
[PR #20](https://github.com/bruceblink/sendmer/pull/20) 已合并。
[CI 47973861239](https://github.com/bruceblink/sendmer/actions/runs/47973861239) 20/20 通过，
五个 stable 原生目标的精确测试全部通过。Linux x86_64、Linux ARM64 和 macOS ARM64 的
持久已验证量均为 262,299 字节，实际请求及发送载荷均为 1,900,557 字节；Windows MSVC/GNU
的持久已验证量均为 491,675 字节，实际请求及发送载荷均为 1,671,181 字节。
五个目标均验证三个完整 blob 不进入恢复数据请求，元数据探测载荷均为 1,192 字节。
候选与合并代码树 `0eca0b36694252eb90b51c3fec9e38e82e358562` 一致；
[合并后 CI 47975059531](https://github.com/bruceblink/sendmer/actions/runs/47975059531) 20/20 通过。
生产协议、公开 API、超时、缓存和安全语义不变。

**2026-12-08 主线开发验收与项目边界调整**：按维护者确认，sendmer 与 RoamSend 独立开发。
sendmer 当前开发门禁为本机真实进程间传输、既有模拟弱网/重启恢复、内容完整性、
缓存清理、适用平台 CI 及普通代码审查。实体双设备、实际 Wi-Fi/热点切换、物理断电与
不可用的专用 Windows 网络隔离实验列为未执行或延期的非阻塞事项；不将其标记为通过。
此前已执行的真实 relay 结果继续有效，不要求每个切片重复验证外部环境。
R13.1 当前开发验收结束，P13.1 Windows 原生资源采样切片完成，当前执行位置转入 E13.1。
客户端 UI、发行与真实窗口验收由其独立项目负责，不阻塞 sendmer 的测试和设计切片。
取消独立自动安全审查及其等待门禁；密码协议的威胁模型、参数与边界验证仍属于普通
设计/代码审查及测试内容，不以此变更替代密码方案确认或削弱生产安全约束。
每个切片通过本地检查、普通代码审查和适用 CI 后合并，合并后清理分支；
正式发行仍单独授权。不重写历史验收事实。

每个方向都需要建立独立提交、验证命令、未执行项和回滚边界。涉及 AlterSendmer 的工作必须先
确认 sendmer 已有公开 API 可以满足需求。核心 API 变更必须先更新本文件、示例、迁移说明和下游
适配清单，再开始实现。
