# sendmer 主线设计与开发计划

本文是 sendmer 唯一的主线设计与开发计划。它合并已发布能力、稳定接口约定、当前阶段路线、
验收条件和延期边界。历史迁移指南、版本设计说明和 Release Notes 继续独立保留，但不再作为
当前开发计划的第二来源。

## 0. v0.14.1 发布后稳定性收敛（2026-12-11）

正式基线为 v0.14.1，Tag 解引用提交 568155b773e88fc3c9038b533dba1bd644b16677。
[正式发行 CI 48657518159](https://github.com/bruceblink/sendmer/actions/runs/48657518159)
11/11 成功，包含五目标构建、不可变 Release 和 crate 发布；实际发布日志明确
为 v0.14.1，crates.io 回读 200。原 v0.14.0 Tag 的发行工作流失败，
不重写、不补发历史 Tag 或 Release。本轮不变更 0.14.1 包版本及第三方依赖。

发布后的 main 常规 CI 48657498385 为 18/20，PAKE CI 48657498374 为 0/4。
已确认两个独立 Cargo.lock 的本地 sendmer 版本仍为 0.14.0；
Linux nightly 真实签名恢复的重复回归首次出现第二次 Core Completed 而未经过
second-stalled。Quinn stable_id 仅在连接生命周期内稳定，底层为连接对象地址；
测试 fixture 对历史请求使用首个匹配会在连接地址及流 ID 复用时误归属节流。
此为与故障日志一致的具体 fixture 缺陷，历史失败未直接记录 ID 复用，
不将代码路径分析表述为已经证明全部偶发失败的唯一根因。

优先完成发布后稳定性切片 S14.1：
1. 同步两处独立锁文件，仅修改本地 sendmer package.version；恢复全部 PAKE。
2. 让测试 provider 对每个新 GET 更新当前请求归属，保留独立完整历史 GET 及原
   1 MiB 屏障、真实缓存缺失范围、撤销及终态断言；覆盖 ID 复用与元数据覆盖。
3. 对齐正式与无上传发行演练的 runner 矩阵，并将版本与发行契约接入正式
   Release Quality Gate；下一次发布不得绕过这些检查。
4. 候选普通 CI 20/20、PAKE 4/4 及合并后主线验收必须通过。
   无上传演练保持仅针对未发布版本，不重新发布或复跑 v0.14.1 正式 Release。

PR #52 已通过候选普通 CI 20/20、PAKE 4/4 并合并，Linux GNU stable 实际复用 provider 键后仍通过原恢复屏障。主线 c132dbe8a25eb811efa2366f0f0a9114c069ed41 的 PAKE 与发布配置通过，普通 CI 48687642309 为 18/20；两个 nightly 平台在导出取消测试的首次 poll 假定失败。追加 S14.1-B：仅在测试构建中使用真实 FsStore 导出进度屏障，保留 Legacy/TM1 取消与 staging 清理断言，并在受影响平台重复验证。完整候选与合并后主线门禁未通过前不关闭 S14.1。

PR #53 的常规 CI 20/20、PAKE 4/4 和两个 nightly 平台导出取消专项 20/20 已通过并合并；main 8d52164024bc60caabaaa7c32f5ba90b209b1901 的真实 Git Tree 与候选一致。主线 PAKE 4/4 与导出取消重复门禁通过，但 Windows MSVC beta 的撤销 Ticket 测试超过原 2 秒总期限。追加 S14.1-C：仅在测试构建记录接收、连接及有序清理阶段的脱敏耗时，增加准确专项重复门禁，不改变任何期限或断言；在取得阶段证据前不判定根因，不提前关闭稳定性阶段。

**S14.1 验收完成（2026-12-11）**：PR #54 候选常规 CI 20/20、PAKE 4/4 通过并 Rebase 合并。
实际 main 为 f38f05d9dfea4ff1f04d117acb3f0f5b8e914183，Git Tree
5de249bb15bf3a298a6e6f92321bd0634b00e367 与候选一致。合并后常规 CI
48695925041 20/20、PAKE CI 48695924935 4/4；签名恢复 10/10、完整 CLI
4/4、Legacy/TM1 导出取消 20/20、撤销 Ticket 5/5。后者实测 0.23–0.72 s，
未复现历史 2 秒总调用超时。保留全部诊断及门禁，历史超时根因仍未确定。
详情见 [48-v0141-post-release-stabilization.md](48-v0141-post-release-stabilization.md)。

**当前研发切片 R13.1-DualPath（2026-12-11）**：基于现有独立 Linux namespace QUIC
故障验收，新增传输中创建备用 veth 并切换路由的真实实验。保留原地址、Ticket、
两端进程及控制 TCP，不允许因切换产生新的 Core attempt 或 signed resume；
实际切断主链路后备用链路必须承载可测量的双向流量，核对签名回执、原始内容、
缓存与资源清理。详见 [49-r131-dual-path-failover.md](49-r131-dual-path-failover.md)。
本轮仅验证同一主机的隔离路由切换，不宣称验证 QUIC connection ID 迁移、实体双设备、
Wi-Fi/热点、Windows 网络切换或断电持久性。不提前修改生产协议、默认期限、
依赖和版本。完整当前候选及合并后 CI 通过后验收该切片。

## 0.1 v0.14.0 历史发行收敛计划（2026-12-09）

当时的唯一发行目标为 **v0.14.0**，停止 v0.13.1 补丁版本发行准备。以下保留历史规划与阶段证据；当前状态以第 0 节为准。
功能开发基线为未发布 0.13.1；A11.2 已将根 Cargo 版本、三个锁文件、
双语安装示例及发行说明收敛至 0.14.0。正式发行由仓库所有者手动启动；
自动研发流程不得创建 Tag、Release 或上传 crate。

发行范围：保留 v0.13.0 既有直接 Ticket/目录传输和已验收恢复、TM1 修复；
新增手工地址定位、可信完整指纹、六词短口令、双方明确确认、单普通文件实际传输。
局域网自动发现、QR UI、多设备、桌面端适配、浏览器、文本/批量输入和自定义 relay
不作为本次发行阻塞。现有恢复安全语义、配额、取消和原子导出不得削弱。

依次完成并验收：
1. 控制连接/接收端 KSF 准入、绝对期限、实际认证及确认，明确连接与工作所有权。
2. Core 准备资源所有者：取消请求、晚到 SendHandle 回收、准备及活动资源预算；
   真实单文件快照摘要与原 SendHandle 绑定，禁止可信宿主拼接任意 Ticket 作为交付。
3. 原连接一次性加密 Ticket、接收验证、实际传输、完成回执与失败结算；
   原有恢复路径保持，撤销和关闭不宣称能召回已交付 bearer Ticket。
4. 正式 CLI 入口与打包集成：明确手工地址/可信 pin 输入、短口令本地输入和双方确认，
   非交互拒绝、错误脱敏、退出码、兼容旧 CLI；原生跨平台真实传输及负向回归。
5. 生产参数/协议普通设计与安全审查，资源压力、弱网、取消、拒绝、过期、重放、
   恢复及输出验收；根默认/最小特性、依赖和发行包一致性。
6. 统一 0.14.0 版本与双语发行说明；无上传演练五个发行目标、安装、SHA-256、
   Sigstore、SBOM、provenance、crates.io dry-run，核验 immutable release 配置和凭证。
   全部前置门禁通过后才进入正式 Tag/Release 授权与发布流程。

当前正式发行基线仍为 v0.13.0。PR #49 的常规 CI 20/20、PAKE CI 4/4；
原生 Windows/Unix CLI、独立控制 TCP/Linux 数据 QUIC、真实资源压力、
签名等待与严格发送结算已取得工程回归证据。PR #50 已完成版本收敛，
准确 head f1b3c66249660c964b1d3f3b232118756cfb28ae 的常规 CI 20/20、
PAKE CI 4/4 和五目标无上传演练 8/8（含 crate dry-run）通过；
合并后 main d84cae5a6eba14de8a7549026f3e50bfef39f4ff 的 Git Tree 与候选一致。
main 常规 CI 首次 Linux GNU nightly 失败，同 SHA 单作业复跑后 20/20，
PAKE CI 4/4。不得把复跑通过视为间歇性失败根因已修复。

当前追加发布前置验收切片：保留真实 signed-resume 撤销语义及原断言，
增加脱敏阶段诊断和 Linux GNU stable/nightly 重复门禁；发布候选源代码
变更重新触发无上传发行演练；仓库配置检查仅在可信 main 只读执行。
须取得最新准确候选的完整 CI、PAKE、五目标演练及合并后门禁证据，
不以旧提交证据代替本切片验收。仓库级 immutable release 和凭证配置
须以实际 preflight 结果为准，凭证存在不等于 registry 发布权限有效。
正式 Tag、Release、crate 发布和 tag 绑定的正式信任链由仓库所有者
发起后按既有正式 workflow 验收，不以本地 rehearsal 信任材料代替。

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

## 1.4 吸收 LocalSend 与 croc 的产品能力

LocalSend 的优势集中在附近设备发现、设备指纹、无外部服务的局域网传输、接收前确认和多种发现
回退路径。其公开协议 v2.2 使用 UDP multicast announcement、HTTP 注册和 HTTPS 证书指纹，
并要求应用处理发现失败、设备自发现和身份确认。[LocalSend 产品说明](https://github.com/localsend/localsend#how-it-works)
和 [LocalSend Protocol v2.2](https://github.com/localsend/protocol/blob/main/README.md)

croc 的优势集中在短口令、PAKE 端到端加密、relay fallback、IPv6 优先、代理支持、断点恢复、
多文件传输、自托管 relay、浏览器接收和短文本发送。[croc README](https://github.com/schollz/croc)
和 [croc Web 说明](https://github.com/schollz/croc/blob/main/web/README.md)

吸收这些能力时使用以下边界：

- sendmer Core 继续负责 iroh 传输、ticket、BLAKE3、manifest、恢复、原子导出和结构化事件。
- AlterSendmer 负责附近设备列表、设备指纹展示、用户确认、QR、短口令输入、历史和视觉反馈。
- 短口令只作为受保护邀请的输入。它不能直接替代 ticket，也不能把未认证的局域网发现结果当作
  可信设备。邀请设计需要绑定会话、设备身份、用途和过期时间，并通过 PAKE 或等效安全机制保护。
- LocalSend 的 multicast discovery 作为独立适配器评估。发现消息不包含完整 ticket、文件名、
  私钥或长期身份。发现结果必须经过用户确认和设备指纹核验。
- croc 的 relay fallback、IPv6/IPv4 路径选择、代理和自托管 relay 运维作为连接能力评估，
  复用 iroh 的公开配置，不复制 croc 的 relay 协议。
- 浏览器接收、短文本和批量输入先做产品与安全评估。文件校验、路径安全、缓存和恢复继续复用
  sendmer 已有流程。

新的生态方向分为四个可验收阶段：

| 阶段 | 负责组件 | 目标 | 进入条件 | 退出证据 |
| --- | --- | --- | --- | --- |
| E13.1 邀请与确认 | sendmer 侧契约与适配器评估；客户端独立验收 | 设计短口令、QR、ticket 保护、设备指纹和接收确认 | 威胁模型、过期规则、重放处理和错误文案明确 | 普通设计/代码审查、协议及状态机测试、适用 CI；下游 UI 独立验收 |
| D13.1 局域网发现 | AlterSendmer adapter | 支持 multicast、HTTP 回退和手工地址，显示设备指纹 | E13.1 通过，平台网络权限和隐私边界明确 | 两台设备发现、确认、拒绝、过期和回退测试 |
| W13.1 浏览器与文本 | 独立 web adapter | 评估浏览器接收、短文本和 QR 入口 | 文件大小、内容保密、浏览器权限和存储边界明确 | 浏览器端到端测试、兼容矩阵和运维成本报告 |
| O13.1 relay 与互通 | sendmer operations | 固定自托管 relay、代理、IPv6/IPv4 和互通方案 | 连接路径、身份保护、限额和日志字段已冻结 | relay 健康检查、跨网络测试和回退说明 |

当前先做 E13.1。先完成 sendmer 侧可执行契约及密码方案的普通设计/代码审查，
再决定生产邀请适配器边界与 D13.1 入口。未经参数确认及适用测试的密码或发现功能
不进入默认构建，也不改变现有 ticket 传输流程。独立客户端的真实 UI 验收不作为本阶段
sendmer 测试模型的门禁。

E13.1 设计草案见 [`01-invitation-confirmation-design.md`](01-invitation-confirmation-design.md)。当前
已冻结威胁模型、邀请信封、生命周期、回退路径和错误文案。协议样例已放入
`tests/fixtures/invitation_*_v1.json`，并通过 `python3 tests/validate-invitation-design.py` 和
`cargo test --locked --all-features --test invitation_design`。PAKE 实现选择、参数确认及真实互操作证据仍是生产实现前的未完成项。内部预审记录见
[`02-invitation-security-pre-review.md`](02-invitation-security-pre-review.md)。
低保真交互原型见 [`03-invitation-ui-prototype.md`](03-invitation-ui-prototype.md)。

**E13.1 生命周期契约切片（2026-12-08）**：新增测试专用 Rust 模型
`tests/invitation_lifecycle.rs`，验证单调时钟有效期、一次只允许一个认证尝试、
滚动 60 秒最多 5 次已准入尝试、累计 20 次认证失败撤销、会话身份绑定、
发送方先确认与接收方确认、任一方拒绝、同一发送方锁下并发接受仅一次成功、
同一会话的可重试失败/取消恢复、终态和关闭撤销。此前文档中的“每个邀请最多 5 次失败”
与累计 20 次撤销矛盾，按 5 次/60 秒及 20 次累计失败的已记录规则明确测试语义；
准入窗口计数包含成功与失败尝试，阻塞或被拒绝的准入不启动认证。
这些规则仅作为候选状态契约，由本轮普通代码审查确认；密码方案与最终参数尚未冻结。
模型不实现 PAKE、QR 解析、真实 Ticket 交付、网络监听、密码学身份核验或 Core 取消。
成功、失败和身份为合成输入，不能将此测试作为运行时身份认证或协议安全证据。
生产实现还须处理认证超时、异步结果关联、加密交付失败以及密钥和 Ticket 生命周期。
已在 Linux x86_64、Rust 1.99.1 运行 12/12 状态机测试并通过该目标 Clippy。
[PR #21](https://github.com/bruceblink/sendmer/pull/21) 已完成普通代码复核及 Rebase 合并；
[候选 CI 47977037814](https://github.com/bruceblink/sendmer/actions/runs/47977037814)
和 [合并后 CI 47978184108](https://github.com/bruceblink/sendmer/actions/runs/47978184108)
均为 20/20 通过。合并提交 d9983c9603ac629cd5092c6ed911e3f015dcfc6d，
代码树 dbb8ad181c4ca00db320b3c62854664d9f1a9517。生产模块、依赖和公开 API 不变。

**E13.1 PAKE 原型切片（2026-12-08）**：按维护者最新方向，PAKE 与直接 Ticket 二维码
均保留。直接二维码仅是 bearer Ticket 的编码载体；短口令邀请通过 PAKE 协商，
双方密钥确认和用户确认后交付加密 Ticket。PAKE 不代替远端定位或 rendezvous。
独立候选契约见 [07-invitation-pake-prototype.md](07-invitation-pake-prototype.md)。
新增独立测试包 tests/pake-prototype，锁定 pakery 0.6.2 的 RFC 9382 P-256 套件，
复跑 RFC 第一个向量、独立上下文摘要，使用 Argon2id 口令标量候选、真实双向密钥确认
和 HKDF/AES-128-GCM 加密合成 Ticket 载荷。错误口令、六类上下文字段修改、旧确认、
畸形 share、密文/nonce/AAD 篡改及载荷上限均有回归。Linux x86_64、Rust 1.99.1
独立原型 9/9 通过，严格 Clippy 通过。候选包 publish=false，test-utils 与根生产
Cargo 依赖图隔离；未取得库独立安全审计证据，不宣称生产密码协议已经实现。
[PR #22](https://github.com/bruceblink/sendmer/pull/22) 已完成普通代码复核及 Rebase 合并，
[普通 CI 47980865501](https://github.com/bruceblink/sendmer/actions/runs/47980865501) 20/20、
[专项 CI 47980865809](https://github.com/bruceblink/sendmer/actions/runs/47980865809) 4/4 通过，
覆盖 Linux Rust 1.91 与 Linux/macOS/Windows stable。主线提交
`803d98353da4b7176701f30e26d85525ec1e4cf0` 与候选代码树一致。

**E13.1 控制通道原型切片（2026-12-08）**：复用隔离 PAKE 密码学实现，新增真实独立进程、
TCP 回环故障注入代理、预固定临时 Ed25519 公钥的持有证明和有界控制帧。
契约见 [08-invitation-pake-control-prototype.md](08-invitation-pake-control-prototype.md)。
按序验证双方 share 签名、cA、cB 和 transcript Ready 签名后才交付加密的合成载荷。
固定 9 字节头，严格限定版本、消息类型和长度，30 秒单调绝对截止时间，拒绝乱序、超长和截断。
14 场景真实进程矩阵重复 3/3 通过，共 42 场景；完整专项测试 13 项通过、1 项子进程专用
入口按设计 ignored。错误口令、上下文及身份签名修改、旧 MAC、确认修改与密文篡改均拒绝。
生产依赖、传输 API 和 Core 行为不变。真实公钥持有证明只针对测试框架预固定的公钥，
不代表发现结果可信；Ready 不是用户同意。
[PR #23](https://github.com/bruceblink/sendmer/pull/23) 已通过普通代码审查、普通
[CI 47983411069](https://github.com/bruceblink/sendmer/actions/runs/47983411069) 20/20
与 [PAKE 专项 CI 47983411039](https://github.com/bruceblink/sendmer/actions/runs/47983411039)
4/4，通过 Rebase 合并。主线提交 29b6ce3ad506699c05590fe50a2dec1b8fdb5f2f，
代码树 b6631cbe146f24f8bc0e5d0ee6f4999c42e539fc。

**E13.1 邀请授权整合切片（2026-12-08）**：将原生命周期实现提取为
`tests/support/invitation_lifecycle/mod.rs`，由根回归及隔离 PAKE 测试共用。
在真实跨进程控制通道接入完整 invitation_id、接收方公钥与 attempt_id 的准入和状态转换，
双密钥确认及 Ready 后增加双方角色签名的独立批准帧，绑定同一 transcript、预知合成摘要
和实际发送方批准；双方决定来自可信本地测试输入。发送方在一次性 accept 中核对授权和
单调截止时间后交付合成载荷，授权后交付失败进入不可重试终态。
隔离候选帧魔数升级为 SMI2，拒绝原不含批准的 SMI1；固定边界与 Core 不变。
契约见 [09-invitation-pake-authorization-prototype.md](09-invitation-pake-authorization-prototype.md)。
Linux x86_64、Rust 1.99.1 专项 28 项通过、1 项子进程入口按设计 ignored，
24 场景矩阵连续 3/3 通过，共 72 场景；共用生命周期模型 13 项通过。
过期和失败交付为确定性本地注入，尚未验证真实用户确认、加密摘要传输、跨连接持久邀请
或全局 KSF 准入。根和隔离包依赖锁定不变，不宣称生产邀请已完成。
[PR #24](https://github.com/bruceblink/sendmer/pull/24) 已合并，主线提交
fb68a93e15b67b03a4cbbc0ca1cfb420de6f1407。普通 CI 47996608144 首轮 Rust 1.91
工具链安装因 static.rust-lang.org TCP 连接超时失败，未修改代码或门禁，仅重跑失败任务，
第 2 次运行 20/20 通过；PAKE 专项 CI 47996608202 4/4 通过。完成当前提交直接代码复核，
额外自动代码审查当时尚未结束。合并后专项 CI 47999090632 4/4 通过。
合并后普通 CI 47999090630 首轮 Windows MSVC stable 失败（job 147249538408）：
恢复范围测试初始 GetRequest 数实际 3、预期 2，后续 PoisonError 是断言失败的次生结果。
仅重跑失败 job，第 2 次运行 20/20 通过；额外请求的真实类型和原因尚未查明，不记为代码修复。
后续需保留各阶段请求、完成/中止统计，区分元数据重试与重复数据请求，不放宽范围断言。

**E13.1 真实 Ticket 交付切片（2026-12-08）**：隔离测试包使用现有 send_handle 及
receive_with_limits_and_cancellation，发送进程持有真实 Ticket，父进程不取得票据。
新增独立摘要加密密钥、SMI3 有界摘要及签名完成回执；双方批准绑定实际解密摘要。
legacy Collection 131,085 字节单文件按精确配额（1 文件、131,085 字节）传输成功，
逐字节内容验证、原子导出结果及完成后接收缓存清理通过；实际 8 场景矩阵连续三轮 24/24。
错误口令、拒绝、密文篡改和 Ticket/hash 不符不启动 Core；回执篡改拒绝发送方成功。
本机专项 31 项通过、2 ignored（子进程入口、明确记录的 TM1 新复现）。
见 [10-invitation-pake-live-ticket-validation.md](10-invitation-pake-live-ticket-validation.md)。
根生产代码、依赖和 API 不变。[PR #25](https://github.com/bruceblink/sendmer/pull/25) 已合并，
主线提交 `ea89abeac214e7e7c6480e0c84c0fa0aef412acc`。
[普通 CI](https://github.com/bruceblink/sendmer/actions/runs/48059868267) 与
[PAKE 专项 CI](https://github.com/bruceblink/sendmer/actions/runs/48059868084) 合并后均通过。

**历史阻塞（PR #25）**：TM1 同样精确配额的真实传输返回 RemoteRejected / Metadata。
初步定位为 DownloadPlan 提前将 TM1 保留 manifest child 计入普通文件与 payload。
新增正向复现 control::live_tm1_exact_payload_quota 当前确实失败，不扩大配额、不认定通过。
下一优先独立 Core 修复验证元数据身份及有界开销，再准确核对 payload 配额；修复后将
TM1 复现恢复为正常测试。Windows 请求观测问题独立核查。仓库 Issues 禁用（创建工单返回
HTTP 410），暂以本计划及上述可核验日志跟踪，不更改仓库配置。
完成真实 TM1 验收后再推进生产适配器和 CLI；直接 Ticket 二维码保持独立，不修改客户端仓库。

**E13.1 TM1 精确配额修复切片（2026-12-08）**：基于上述合并提交，仅在原始 Collection
总量超限且至多一个有界 manifest 的扣除可能满足配额时，使用已验证 hash sequence 获取并
校验 Collection metadata 和唯一保留 manifest 的完整内容、大小、哈希及文件载荷映射。
Collection metadata 预检上限为既有 hash sequence 元数据字节上限，manifest 为既有 8 MiB 上限；
独立临时内存 Store 只用于解析，不写入持久缓存，不修改恢复布局、总传输字节或最终导出验证。
重复名称、重复保留项、非 TM1、畸形或超大 manifest、未声明载荷、实际大小不符均不得取得配额扣除。
首次下载与恢复使用相同的扣除结果；仍以实际普通文件数及字节限制判断准入，保留有界元数据重试、
连接与元数据超时分类。无 manifest feature 和未超限的原有路径不执行新预检。不扩大公开 API、
依赖或版本，不变更协议和客户端仓库。
Linux x86_64 / Rust 1.99.1：根全功能 300 项通过（含 3 文档测试），3 项既有 opt-in ignored；
专项 32 项通过，仅子进程入口 ignored，真实 TM1 精确配额复现已恢复为正常测试。
新增 3 项恶意映射单元测试与 2 项 CLI 集成测试，覆盖目录、空文件、超限拒绝与真实接收进程强杀重启、
重开 Store 的缺失范围、逐字节内容及缓存清理。普通及专项严格 Clippy、格式、无默认 feature 检查、
代码大小（123 文件）及自测、邀请样例、版本契约通过。Clippy 首轮发现两个单元素迭代器 lint，
仅修正该测试写法，随后 3 项相关单元测试复验通过；全量与专项日志来自该 lint-only 修正前的同一生产代码。
根全量日志 SHA-256 `17f1b848a54f2bd7b63488c414a14ce5423ed6ee1064941e3af99c3cb9c2151d`；
专项日志 SHA-256 `7e3009be4bd8f3246a418e538b396ef31ee9ec21771fea3a7a84a38804478a8c`；
修正后单元复验日志 SHA-256 `9d2d45bdfd4a446c9b9e32d1ecf076855a36a691a1e18eb3d6bda40f871ef14c`。
跨平台 CI、真实 relay/弱网及此前 Windows 偶发额外请求的独立修复不计入本地验收。
当前修复候选尚待远端适用 CI；后续生产邀请适配器与 CLI 仍须独立开发及验收。

**E13.1-A 邀请注册表与全局资源准入切片（2026-12-08）**：基于已经合并的 TM1 精确配额修复
[PR #26](https://github.com/bruceblink/sendmer/pull/26)，复用根测试与 PAKE 测试共享的邀请生命周期，
新增进程内候选注册表。候选契约见 [11-invitation-registry-admission.md](11-invitation-registry-admission.md)。
默认候选限制为 64 个记录、4 个认证工作槽、128 MiB KSF 预留与 20 次/60 秒全局准入；
每次 Argon2id 预留 64 MiB，因此最多同时 2 个许可。保留单邀请原有频率、失败次数及截止时间。
在统一状态锁内绑定实例、generation 和尝试，原子准入、结算和授权；工作许可不可克隆，
到期、撤销、清除记录或关闭均不能提前释放正在运行工作的预留。失败及 Drop 释放一次，
终态记录保留至原截止时间；旧会话及旧工作不得改变替换记录。
现有 PAKE 单连接发送方由可信进程入口创建注册表并登记邀请，控制协议显式接收共享注册表；
Gate 不得自行创建注册表或登记邀请。并行真实 KSF 测试使用同一 Gate 准入入口；
补充未知邀请、重复准入、撤销后失败结算及一次性授权回归。
修正 Gate 所有权前的候选实测记录：Linux x86_64 / Rust 1.99.1，根邀请生命周期和注册表测试
26/26 通过（含 13 项新增注册表测试），
隔离 PAKE 专项 46 项通过、1 项子进程入口按设计 ignored。根目标及专项严格 Clippy、格式检查、
代码大小（125 文件）及其 5 项自测通过。初次根目标测试发现全局频率限制与单邀请繁忙的错误
优先级断言不符，已明确全局准入限制优先，并复验通过；未降低准入限制。
根目标日志 SHA-256 `2da2eba570a80337ea82cb5910fb77904807216cfddb3873390a1327498ec0ed`；
专项日志 SHA-256 `a1f377100555cd12c368a7e99a9b57e1e163e4ff7ae2b2b5fcf11a5827f8489b`。
上述日志属于原候选，不作为 Gate 所有权修正后新提交的验收证据。
完整工作区、非 Linux 原生平台和 Rust 1.91 以修正后提交的 CI 结果为准。
当前仍为隔离候选：不宣称生产监听器、多进程限额、真实 RSS 上限或参数已验收。
该切片 [PR #27](https://github.com/bruceblink/sendmer/pull/27) 已 Rebase 合并；
主线 cdb27a8428ceb501efb403d99749b53000630415 的
[常规 CI 48191191284](https://github.com/bruceblink/sendmer/actions/runs/48191191284) 20/20 与
[PAKE CI 48191191281](https://github.com/bruceblink/sendmer/actions/runs/48191191281) 4/4 均通过。
后续生产适配器仍须独立验证实际监听器、资源基准、可信确认及已授权 Core 的取消联动。

**E13.1-A 有界发送工作所有者切片（候选，2026-12-09）**：复用已合并 Registry 和 SMI3
控制协议，建立测试专用发送所有者。候选连接槽上限 4，独立于已有认证工作及 KSF 预算；
已接入 socket 在启动线程前检查连接槽和 Gate，许可由工作持有，连接槽直到 join 才回收。
所有者关闭先禁止新准入、撤销可撤销记录，再关闭 socket 并 join 全部工作。
现有独立进程发送方使用同一所有者；新增真实回环并发、超限、超时和关闭回归。
详细边界与验收见 [12-invitation-sender-workers.md](12-invitation-sender-workers.md)。
2026-12-09 在 Sprite Linux x86_64 / Rust 1.99.1 修复原候选 Rustfmt 门禁，
新增真实 TCP 回环 3/3 及完整 PAKE 专项 50 项通过、0 失败、1 项原有子进程入口 ignored；
专项严格 Clippy、两套工具链专项格式检查及主项目格式检查通过，日志见候选契约。
随后 Sprite 完整工作区全特性 313 项通过、0 失败、3 项原有 opt-in ignored，
主项目严格 Clippy 及无默认特性检查通过；日志见候选契约。
[PR #28](https://github.com/bruceblink/sendmer/pull/28) 修正后常规 CI 48202373274 20/20、
PAKE CI 48202373272 4/4 通过，普通代码审查完成，已 Rebase 合并至
f9d580ced3ff7888e86b1276de9b65352bd65389，实测树与主线树一致。
合并后 CI 48203375984、48203375990 独立核验。
仍不宣称生产监听器、真实 RSS 上限或生产取消期限已经验证。

**E13.1-A 有界本地监听与可信路由切片（候选，2026-12-09）**：
复用 SenderOwner、Registry、Gate 与既有 SMI3，新增仅供隔离测试的 ListenerOwner。
可信本地入口预配固定 Context 和密钥，每个候选路由绑定独立 IPv4 回环端口；
所有端点共用一个 SenderOwner，不从网络数据选择或创建邀请。
候选端点上限 4；每次非阻塞轮询每端点最多 accept 一次，不建立待准入连接队列。
连接上限和 KSF 预算保持独立；已完成工作仅在 join 后回收槽位。
关闭顺序为停止所有监听端点、关闭 Registry、shutdown 受管连接并 join。
新增真实回环容量、突发连接、跨端点上下文绑定、并发 PAKE 与关闭回收回归。
契约见 [13-invitation-listener-routing.md](13-invitation-listener-routing.md)。
Sprite Linux x86_64 / Rust 1.99.1 实测新增监听器 4/4、完整 PAKE 54 项通过，
0 失败、1 项原有子进程入口 ignored；专项严格 Clippy、两套工具链专项格式检查、
代码规模门禁 129 文件与 5 项自测、邀请样本和指纹向量通过，日志 SHA-256 见契约。
本候选不重复计算基线根工作区实测。
[PR #29](https://github.com/bruceblink/sendmer/pull/29) 常规 CI 48204816314 20/20、
PAKE CI 48204816082 4/4 通过，普通代码审查完成，已 Rebase 合并至
82e321b58db0f5fc14d0fe93daa37328212cc28f，主线树与实测树一致。
合并后常规 CI 48206397366 20/20、PAKE CI 48206397358 4/4 均通过。
本切片不引入新线协议，不是生产发现或多路复用路由，不宣称内核 backlog、RSS、
网络洪泛、生产 Core 取消或真实用户确认已验收。

**E13.1-A 已授权真实 Core 会话取消联动切片（候选，2026-12-09）**：
在已合并的 ListenerOwner 与 SenderOwner 上接入可信本地取消测试配置。
实际发送者持有 SendHandle，独立进程接收者仅通过既有 SMI3 获得真实 Ticket。
在观察到实际部分传输后，分别验证接收方 watch 协作取消与发送方关闭所有者。
接收端本地截止时间改为请求协作取消并等待 Core 返回，不直接丢弃运行中的 receive future。
Legacy 与 TM1 四种组合均验证终态、无最终或暂存导出、缓存锁释放、实际持久存储重开、
非零已下载数据与未完成缺失范围；接收方取消后验证同一邀请不得再次交付。
原同进程试验因 Core 默认复用进程端点身份无法连接，改为独立接收进程，不修改生产身份语义。
Sprite Rust 1.99.1 新增两项测试、四场景通过，连续三轮复验 12/12 场景通过；
完整 PAKE 56 项通过、0 失败、1 项原有子进程入口 ignored；
严格专项 Clippy、两套工具链专项 Rustfmt、主项目格式、代码规模 130 文件及 5 项自测、
邀请样本与指纹向量均通过。证据见 [14-invitation-core-cancellation.md](14-invitation-core-cancellation.md)。
原候选常规 CI 48208776841 20/20 通过，PAKE CI 48208776805 为 3/4；
Windows sender-owner close 场景缺失终态证据，根因尚未确定。
已区分实际 Core 与 Evidence 错误，保留截止时间竞争中的真实终态并新增一致性拒绝回归。
修订后 Sprite 完整 PAKE 57 项通过、0 失败、1 项既有子进程入口 ignored，
专项严格 Clippy 与格式、代码规模及设计门禁通过，见候选契约第 5 节。
诊断修订常规 CI 48211547939 20/20 通过，PAKE CI 48211547897 为 3/4；
Windows 新证据确认发送方关闭场景的接收端实际 Completed，而非证据写入问题。
修订 Worker 独立 stop 信号、Core handle 资源任务和受管控制 I/O 有界取消检查，
取消不依赖阻塞 SMI3 读取返回，实际资源任务由 Share 唯一回收。
新增无 socket shutdown 的控制取消及无控制连接的真实 Core 取消回归 2/2，
真实 Legacy/TM1 四场景通过；Sprite 完整 PAKE 59 项通过、0 失败、1 项既有 ignored，
严格专项 Clippy、两套工具链格式、代码规模 131 文件与设计门禁通过。
具体证据与未证明边界见候选契约第 6 节。最终 head 常规 CI 48216263964 20/20、
PAKE CI 48216263882 4/4 通过；Windows 真实关闭场景均通过。
Sprite 精确代码树根工作区 313 项通过、根 Clippy 与无默认特性检查通过，
追加三轮真实取消复验 12/12 通过。[PR #30](https://github.com/bruceblink/sendmer/pull/30)
已审查并 Rebase 合并至 86bb5d729b16435fb24132b3e14d0221206a8854。
合并后 PAKE CI 48217597714 4/4 通过，常规 CI 48217597683 首次 19/20：
Windows MSVC Beta 缺失范围证据测试初始请求数 3 而非 2；已触发失败 Job 复跑，
原因尚未确定，不修改或绕过原恢复断言。后续合并需确认该基线门禁。
不修改生产协议、公开 API、生产依赖、原绝对截止时间、资源上限或现有取消断言。
未宣称生产取消硬时限、跨进程撤销 bearer Ticket 或生产监听器验收。

**E13.1-A 单邀请定向撤销与并发会话隔离切片（候选，2026-12-09）**：
复用可信固定路由、共享 Registry、Worker 独立 stop 与 Core 资源任务。
通过可信邀请 ID 定向撤销：先执行 Registry 撤销，再只停止该 ID 的受管工作；
保留有界路由墓碑，拒绝重入及重绑；未知 ID 无副作用，重复操作保留原结果，
已终态或 Registry 失败的已知路由仍停止对应工作但不伪报撤销成功。
工作槽与 KSF 许可不提前释放，正常 reap/join 负责回收。
两个独立接收进程的真实 Core 会话均达到部分进度后撤销一方，
另一方不收 stop，经本地观察屏障释放后完整导出；两种 Legacy/TM1 交叉组合通过。
Sprite Linux x86_64 / Rust 1.99.1 新增 4/4 测试、重复 4/4 通过，
完整 PAKE 63 项通过、0 失败、1 项原有忽略；严格 Clippy、
两套工具链专项 Rustfmt、主项目 Rustfmt、132 文件规模门禁及设计向量通过。
[15-invitation-targeted-revocation.md](15-invitation-targeted-revocation.md)
记录实际证据与边界。PR #30 合并后常规 CI 48217597683 复跑恢复 20/20。
[PR #31](https://github.com/bruceblink/sendmer/pull/31) 常规 CI 48219109542 20/20、
PAKE CI 48219109588 4/4 通过；四个原生专项 Job 均为 63 项通过；
Sprite 精确候选树完整根工作区 313 项通过，根 Clippy、无默认特性检查通过。
已审查并 Rebase 合并至 6d019536fc5f9a474f090c937a08db432c76ede2。
合并后 PAKE CI 48220295868 4/4，常规 CI 48220297399 的 Windows MSVC Nightly
过期测试首次超时，job 148022887641 复跑通过，工作流最终 20/20。
未确认底层过期超时及此前缺失范围异常根因，不放宽原断言。
不引入生产撤销通道、密钥分发或多路复用，不宣称撤回已经交付的 bearer Ticket。

**E13.1-A 已授权邀请终态结算切片（候选，2026-12-09）**：
在 PR #31 已验收并合并的主线继续开发。
Gate 持有已接受交付的结算义务；仅现有签名回执验证成功后，
通过 Registry.complete_delivery 复用 CoreOutcome::Completed 将原会话置为 Used。
后续本地 provider 清理失败不重新打开授权；失败或缺失回执保守消费交付，
不根据 EOF/控制异常推断远端可重试结果。未结算 Gate 释放时尝试失败结算，
Registry 原有所有者、generation、会话、过期与撤销检查保持权威。
重复/迟到回执不得重新授权；成功并发 Core 与撤销并发 Core 的 Registry 终态分别为 Used/Revoked。
Sprite 完整 PAKE 67 项通过、0 失败、1 项既有忽略；共享生命周期 26 项通过，
Rust 1.91.0 和 1.99.1 各自独立 -D warnings 生命周期测试 26/26；
根和 PAKE 严格 Clippy、两套工具链专项 Rustfmt、132 文件规模及设计门禁通过。
见 [16-invitation-terminal-settlement.md](16-invitation-terminal-settlement.md)。
保留既有同一会话 retry 状态模型；终态结算切片未开放真实控制适配器的 retry 转换。
[PR #32](https://github.com/bruceblink/sendmer/pull/32) 最终 head 常规 CI 48222523941 20/20、
PAKE CI 48222523363 4/4 通过；Sprite 精确候选树完整根工作区 313 项通过，
根 Clippy、无默认特性检查通过；普通审查完成，Rebase 合并至
9fafab2629d684234d3b79167d445551dfa71c79。
合并后常规 CI 48223747201 20/20、PAKE CI 48223747248 4/4 均通过。
本切片不改变生产协议、公开 API、依赖、资源限制或原有取消断言。

**E13.1-A 同一授权会话缓存恢复切片（候选，2026-12-09）**：
复用 PR #32 已验收主线、原 PAKE、原双方确认、原一次性 Ticket 交付、
原控制连接及发送 Share。可信本地测试接收者在观察真实部分进度后主动取消第一次 Core，
核验实际返回与合法 Cancelled 事件，重新打开未完成的持久缓存并释放检查 Store。
在同一接收进程、同一授权交互、同一借用 Ticket、同一精确配额及原有截止时间内，
至多启动一次第二 Core 接收。拒绝额外 PAKE 准入；两次 Core 事件各自独立会话 ID，
最终完整导出、缓存清理、唯一签名完成回执与 Registry Used 结算。
撤销场景在第一次 Core 已结算、第二次尚未启动时停止并 join 原发送工作；
关闭原控制连接使第二次调用被拒绝，部分缓存仍可打开。
本地观察屏障不是生产授权信号；无输入的 socket peek 不证明远端 Registry 活跃。
发送方仍保留原 Accepted(active=true) 义务至最终回执，不实现新的 sender-side retry 转换。
不声明实际线上缺失请求与已验证缓存范围完全一致、不声明所有撤销竞争均已解决。
Sprite 新增两项测试覆盖 Legacy/TM1 四场景，首轮及复验均通过；
完整 PAKE 69 项通过、0 失败、1 项既有忽略，严格 Clippy、两套工具链专项 Rustfmt、
134 文件代码规模及设计门禁通过。见 [17-invitation-same-session-cache-resume.md](17-invitation-same-session-cache-resume.md)。
[PR #33](https://github.com/bruceblink/sendmer/pull/33) 常规 CI 48225159870 20/20、
PAKE CI 48225159913 4/4 通过，Sprite 精确树追加完整根工作区 313 项通过，
根 Clippy、无默认特性检查通过，普通审查完成。
已 Rebase 合并至 3706c467b53f9e3395eb44c4042f8a01ea64ed42。
合并后常规 CI 48226271226 20/20、PAKE CI 48226271213 4/4 均通过。
不修改生产 Core、公开 API、依赖或资源限制。

**E13.1-A 签名恢复授权及撤销竞争切片（候选，2026-12-09）**：
在原 PAKE 控制连接上新增仅隔离原型使用的 ResumeRequest/ResumeGrant 固定 64 字节签名帧。
原邀请/attempt、双方身份、摘要、签名确认、原加密 Ticket 摘要及固定恢复序号绑定；
发送方签名另绑定原请求。发送方本地可信恢复模式选择该路径，不由网络选择。
Registry 在同一锁内核验原所有者、generation、Accepted(active=true)、过期、撤销，
每记录至多发放一次恢复许可，失败交付不返还许可。维持原活动交付结算义务，
不根据接收方声明推断远端 CoreOutcome，不开放再次 PAKE、第二次 Ticket 交付或生产 retry 接口。
接收者必须验证签名许可才启动第二次 Core，保留原接收预算与连接检查；
实际验证撤销先于许可、许可已验证但第二次调用尚未启动时的两种停止场景。
授权先于撤销的并发结果可以存在；不承诺撤回已交付 bearer Ticket、阻止已缓冲字节，
不宣称穷尽许可后实际传输中的取消/最终提交竞争。
Sprite 恢复相关测试 7/7、真实恢复复验 3/3（各含 Legacy/TM1），
完整 PAKE 74 项通过、0 失败、1 项既有忽略；共享生命周期 Cargo 28/28，
Rust 1.91.0 与 1.99.1 独立 -D warnings 各 28/28；
根及专项严格 Clippy、两套工具链专项 Rustfmt、135 文件规模和邀请设计门禁通过。
见 [18-invitation-signed-resume-grant.md](18-invitation-signed-resume-grant.md)。
新帧仅是未冻结隔离候选；不修改生产协议、Core、公开 API、依赖或配额。
原候选常规 CI 48228429593 20/20 通过，PAKE CI 48228429700 为 3/4；
macOS 恢复请求前撤销场景返回 Io 而非 Closed，具体系统错误码未记录。
修订在签名请求写入前检查已观察 EOF，保留签名许可及许可后边界检查，
新增真实 TCP 半关闭且零请求字节回归，未知 Io 不重新分类。
Sprite 恢复相关 8/8、完整 PAKE 75 项通过、0 失败、1 项原有忽略，
真实恢复复验 3/3、专项严格 Clippy、格式、135 文件规模与设计门禁通过；
证据见候选契约第 5 节。该修订 macOS 原三种真实恢复场景均通过，
但新增半关闭回归在对端关闭后设置 SO_RCVTIMEO 时返回 EINVAL（OS 22）。
仅将测试超时初始化移至关闭前，保持零请求字节断言；
最终 Sprite 恢复相关 8/8、完整 PAKE 75 项通过、严格专项 Clippy 与静态门禁通过。
前一精确修订根工作区 315 项通过、根 Clippy 与无默认特性检查通过。
见候选契约第 6 节；最终 head 常规 CI 48231578601 20/20、PAKE CI 48231578521 4/4，
macOS 75 项原生测试通过。Sprite 最终精确树完整根工作区 315 项通过，
根 Clippy 与无默认特性检查通过。普通审查完成，
[PR #34](https://github.com/bruceblink/sendmer/pull/34) Rebase 合并至
9bf7bcb689580ee94bed0440eb4eb55201daae90。
合并后常规 CI 48232655639 20/20、PAKE CI 48232655768 4/4 均通过。
未放宽原断言、超时或资源限制；原 Err(Io) 具体系统错误码仍未确定。

**E13.1-A 恢复运行期间撤销及导出后结算竞争切片（候选，2026-12-09）**：
原第二次 Core 调用期间增加独占控制连接的非阻塞检查 future，与 Core future、
原绝对截止时间共同 select。观察到控制异常后请求现有 watch 协作取消并等待实际 Core 返回；
不脱离 cleanup，不将 EOF 推断为 Core Cancelled，不把已完整导出伪造为取消。
保留实际合法 Core 终态；完成时验证字节及缓存清理后再次检查控制边界，
已撤销的原邀请不得通过迟到回执转入 Used。
新增 Legacy/TM1 第二次接收真实新增进度后撤销、实际完整导出后且回执前撤销场景；
前者核验合法 Cancelled 或可重试传输失败、未导出、持久缓存重开及新增已验证字节，
后者保留完整输出和已清理缓存，Registry 保持 Revoked。独立测试覆盖真实 socket EOF
触发协作取消、等待结算结果、完成和控制关闭同时就绪，以及 Registry 完成/撤销竞争。
Sprite 最终完整 PAKE 80 项通过、0 失败、1 项原有忽略，五项真实恢复回归复验 5/5，
共享生命周期 Cargo 29/29；Rust 1.91.0 和 1.99.1 独立 -D warnings 各 29/29；
根及专项严格 Clippy、两套工具链专项 Rustfmt、135 文件规模及设计门禁通过。
见 [19-invitation-running-resume-revocation.md](19-invitation-running-resume-revocation.md)。
仅隔离原型及共享测试；不改变生产 Core 或原子导出，不承诺文件系统提交内部竞争已穷尽，
不冻结生产协议或声明远端 Ticket 可撤回。
[PR #35](https://github.com/bruceblink/sendmer/pull/35) 常规 CI 48235952037 20/20、
PAKE CI 48235952128 4/4 通过；四个原生 PAKE Job 均通过 80 项。
普通审查完成，Rebase 合并至 40f4021d95d3ae569979bd98a6aca1428cd8a057，
合并后常规 CI 48239284332 20/20、PAKE CI 48239284279 4/4 均通过。
完整根工作区由当前候选 CI 验收，未重新执行 Sprite 完整根工作区。

**E13.1-A 生产适配器迁移评估与 KSF 实测切片（候选，2026-12-09）**：
基于 PR #35 通过的隔离原型，对照生产 Core 公开 API、准入、密码依赖及可信用户确认边界。
候选生产适配器采用独立、非默认包，继续消费 crate-root Core API；先做手工定位和单普通文件，
暂不把预固定双方公钥、固定口令、测试 bootstrap、Policy 自动 Allow 或观察文件移入生产。
确认实际 SendHandle 已提供 hash、size、entry_type、close/cancel、状态订阅；
一般目录精确文件数、准备阶段有序取消、单调有效期及双端真实身份建立仍须独立验收。
新增隔离手工资源探针及 Linux wait4 逐子进程采样工具；0/1/2 个认证工作各 5 次，
KSF 批次耗时中位数分别 0.003/169.831/191.847 ms，
峰值 RSS 中位数分别 16,632/77,628/143,304 KiB。
双工作预留 128 MiB 不等于进程 RSS 上限；不得据此冻结生产参数或忽略 Core、连接及清理预算。
根正常依赖图仍无 Argon2/pakery，测试专用确定性构造仅保留在独立测试包。
完整 PAKE 80 项通过、0 失败、2 项忽略（新增手工资源采样入口，原有子进程入口）；
严格专项 Clippy、格式、137 文件规模及设计门禁通过。
详见 [20-invitation-adapter-transition.md](20-invitation-adapter-transition.md) 和
[原始资源采样](evidence/2026-12-09-invitation-ksf-linux-x86_64.json)。
[PR #36](https://github.com/bruceblink/sendmer/pull/36) 常规 CI 48241124771 20/20、
PAKE CI 48241125022 4/4 通过；普通审查完成，Rebase 合并至
24e34a0bf32ce1abfa056cbbd2e8f1f4c717606e。合并后常规 CI 48244021459 20/20，
PAKE CI 48244021525 首轮和复跑均为 3/4：macOS 两处重放检查单次 poll 返回空结果。
主线该门禁仍为红色；不能将单次非阻塞 accept 未就绪冒称实际接受或拒绝。
生产迁移前需确认密码参数、真实 offer/身份绑定、随机源失败、独立资源预算、绝对期限与清理；
不新增根生产依赖、公开 API 或默认功能。

**E13.1-A1 独立密码协商与邀请 bootstrap 候选（候选，2026-12-09）**：
新增独立 publish=false 包 adapters/invitation（sendmer-invitation），
不作为根 crate 默认或可选依赖；从原隔离测试提取现有 Context、KSF、角色化 SPAKE2、
密钥确认、AEAD、签名证明，旧原型直接调用同一实现，固定 RFC 向量仍留在测试包。
复用依赖库 ChaCha20 CSPRNG，以可失败 OS entropy 生成种子；取消真实协商的 UnwrapErr，
通过私有失败注入测试发布、接收尝试、PAKE share 生成和 AEAD nonce 路径。
新增未冻结 91 字节公开 offer 和 80 字节 attempt hello，UUIDv4、完整指纹外部 pin、
原发布记录摘要绑定及双方公钥持有证明；实际生成身份并完成真实 PAKE。
固定原 171 字节 Context、v1 指纹向量、原 proof purpose、密钥派生和一次性载荷语义。
共享单一 KSF 预留常量，根默认及最小依赖图无候选密码依赖，独立正常图无 test-utils；
根打包清单仍包含共享常量且不包含独立适配器包。原有四 Job 专项 CI 增加独立库
正常构建、feature graph、测试及 Clippy 门禁。
并修复 PR #36 合并后两处 macOS 重放观察竞态：复用统一有界同连接轮询，
拒绝断言及原期限不变。旧主线 PAKE CI 仍红，须以本修订的准确 head 完整 CI、
特别是 macOS 原生成功修复证据，以及普通审查作为合并门禁，不反复复跑旧代码。
Sprite 独立库 Rust 1.91.0/1.99.1 各 8/8 与严格 Clippy 通过，
完整 PAKE 80 项通过、0 失败、2 项既有忽略，根生命周期 29/29，
Rust 1.91 独立生命周期 29/29，根/专项严格 Clippy、格式、144 文件规模、
设计门禁和 KSF 手工采样烟测 3/3 通过。
详见 [21-invitation-bootstrap-candidate.md](21-invitation-bootstrap-candidate.md)。
[PR #37](https://github.com/bruceblink/sendmer/pull/37) 常规 CI 48248893540 20/20、
扩展 PAKE CI 48248893637 4/4 通过；macOS 原两处重放观察回归均通过。
普通审查完成，Rebase 合并至 0627d42dabb30a950f8cf831aa38aafd94eaa962；
合并后常规 CI 48251790231 20/20、PAKE CI 48251790220 4/4 均通过。
本切片不是生产协议冻结或完整 A1 结束；根生产源码、Cargo.toml/Cargo.lock、
现有直接 Ticket 路径及配额不变。

**E13.1-A1 固定词表、六词生成与规范化切片（候选，2026-12-09）**：
引入 EFF 2016 年原始 Large Wordlist 数据，固定 7,776 个唯一词及 SHA-256，
保留四个原带连字符词和作者/来源/许可说明；Windows checkout 保持原始字节。
以现有可失败 OS 随机源独立有放回抽取六词，u16 拒绝采样仅接受 0..62208，
每词恰好对应八个接受值，单词最多 128 次随机抽取，失败不返回部分口令。
规范化 v1：最大 256 字节，仅 ASCII 字母、空格、连字符；统一小写，
空格为明确边界，连字符可为词内字符或分隔符，要求唯一六词字典解释，
规范化为单空格连接的六个原词；拒绝歧义、非法字词、控制字符及非 ASCII。
ShortCode 无 Debug/Display/Clone/序列化，使用 Zeroizing 存储，
仅显式本地 expose；真实 bootstrap 两端 typed start_pake 复用原 KSF 与 PAKE。
未冻结 offer schema 2 固定 128 字节，原 91 字节字段后追加词表版本 u16、
规范化版本 u16、词数 u8 和 32 字节原文件 digest；拒绝旧长度/未知 profile。
现有 171 字节 Context 通过完整 offer digest 绑定这些字段，原 v1 指纹、hello、
KSF 参数、原低层测试向量及一次性交付不变，不开放生产端口。
Sprite 独立库 Rust 1.91.0/1.99.1 各 14/14、两套严格 Clippy 通过；
完整 PAKE 80 项通过、0 失败、2 项既有忽略，专项严格 Clippy、格式、
146 文件规模及设计门禁通过；独立正常依赖图仍无 test-utils，根发行范围不变。
详见 [22-invitation-short-code.md](22-invitation-short-code.md)。
[PR #38](https://github.com/bruceblink/sendmer/pull/38) 常规 CI 48254717292 20/20、
PAKE CI 48254717320 4/4 通过；普通审查完成，Rebase 合并至
fdffa3884a7af904485ee25150340dd91d114ab4，合并后常规 CI 48258750274 20/20、
PAKE CI 48258750335 4/4 均通过。A1 尚未完成生产参数确认。

**E13.1-A2 本地发布所有者、单调期限与认证准入切片（候选，2026-12-09）**：
将原 tests/support/invitation_lifecycle 的唯一状态机与 Registry 迁至
shared/invitation/lifecycle，由根集成测试、原 PAKE 原型、独立库共享同一源码。
正常独立库仅开放 typed publication/admission/authentication 所有者；
旧确认、一次性交付、回执、retry 转换保留在同源码的测试范围，不开放生产调用。
每个可信 AdmissionOwner 共享原 64 记录、4 worker、128 MiB KSF 预留（实际 2 槽）、
20 次全局滚动准入和每邀请 5 次/60 秒、20 次认证失败撤销规则；非进程全局硬 RSS 门禁。
可信本地发布创建随机 offer 和六词；墙钟只用于原 offer 期限展示及接收侧 preflight，
Registry 以生成开始时的单调绝对期限为权威，在锁内采样实际时钟，
不因生成、等待锁、迟到登记或时钟回退延长期限。
Publication 绑定原 Registry/ID/generation；旧 token 不能准入或撤销替换记录。
发送端验证严格 hello、原 offer digest、接收者 share 签名后申请许可，
实际 KSF、PAKE MAC 及原 Ready 签名校验持有同一唯一许可；每个边界检查原期限。
认证成功才释放许可并生成不暴露应用密钥/交付能力的 Authenticated；
放弃、错误和过期走原失败结算，已认证未授权会话释放时保守撤销。
撤销/关闭不提前释放活动许可，不是 worker join 或已交付 Ticket recall。
Sprite 两套 Rust 工具链独立库 51/51（含共享契约 32 项），根生命周期 32/32、
完整 PAKE 83 项通过、0 失败、2 项原有忽略；根/独立库/专项严格 Clippy、
根无默认特性检查、格式、149 文件规模及设计门禁通过。
详见 [23-invitation-monotonic-admission.md](23-invitation-monotonic-admission.md)。
[PR #39](https://github.com/bruceblink/sendmer/pull/39) 常规 CI 48264008401 20/20、
PAKE CI 48264008541 4/4 通过，普通审查完成，Rebase 合并至
9be4ece01aef411e037380f8aa098591b756d1ef；
Sprite 同树补充完整根工作区 319 项通过、0 失败、3 项既有忽略；
合并后常规 CI 48265645553 20/20、PAKE CI 48265645448 4/4 均通过。

**E13.1-A2 可信本地决策与一次性授权预留切片（候选，2026-12-09）**：
独立库增加接收者消耗式认证状态与本地单调期限检查，保存实际双方 share/MAC transcript；
共享原 purpose 4/5 签名编码及固定 65 字节决策帧，原 PAKE 原型直接复用。
发送端 Authenticated 仅接受可信本地准备的固定 50 字节单文件摘要，
用既有一次性 summary key 加密；接收端严格解密解析、根类型/文件数和本地字节上限检查。
双方明确本地回调接收已绑定邀请/attempt、对端临时指纹与相同摘要；
发送端先决策，接收端须验证原发送者允许签名后才调用本地决策，
拒绝或迟到/错误签名不会进入授权。Registry 确认/接受与失败结算复用原唯一状态机；
回调和密码运算不持 Registry 锁，决策后重新检查权威期限和撤销。
仅生成不可克隆 Authorized 预留及接收端本地 ReceiverAuthorized，
没有生产 Ticket 读取、加密交付、解密或 Core 访问；放弃未履行的预留消费为 Used，
已撤销/过期记录不被复活。待绑定实际 SendHandle 和快照摘要才开放交付。
Sprite 两套工具链独立库各 60 项通过（含共享生命周期 32 项）、根生命周期 32/32、
完整 PAKE 83 项通过、0 失败、2 项原有忽略；根/独立库/专项严格 Clippy、
无默认特性、格式、151 文件规模及设计门禁通过。日志见
[24-invitation-local-consent.md](24-invitation-local-consent.md)。
[PR #40](https://github.com/bruceblink/sendmer/pull/40) 常规 CI 48269497138 20/20、
PAKE CI 48269496880 4/4 通过，普通审查完成，Rebase 合并至
ee877a61cbbf95b662eb6e3dd10456a916b5c2c3；合并后常规 CI 48272457259 20/20、
PAKE CI 48272457028 4/4 均通过。可信 UI 实际人机操作、Core 准备与交付绑定仍未验收。

**E13.1-A2 v0.14.0 手工地址 TCP 控制与资源所有权切片（候选，2026-12-09）**：
新增独立库 control 模块，显式本地 bind/手工 SocketAddr connect，使用外部可信完整 pin；
实际 offer、hello、share、MAC、Ready、加密摘要和双方签名决策在原 TCP 连接完成。
固定 9 字节帧头及固定长度正文，先验证类型、顺序、长度，不按网络长度分配。
单服务 ControlOwner 共享最多 4 个活动连接（含出站 connect）及 128 MiB KSF 预留
（64 MiB/工作，最多 2 个发送/接收合计许可），原 sender Registry 准入/限流不变。
非阻塞 accept 前持连接许可，实际 socket 和许可共同持有至释放；
5 秒连接期限、30 秒认证阶段期限、原邀请绝对期限，部分 I/O 不续期。
关闭及撤销为协作停止，活动 I/O 在下一检查边界退出，实际工作持有许可至结束；
不声称能抢占 KSF/可信宿主回调或自动 join 外部工作。
认证后保持同一连接及原状态；双方确认只生成原一次性授权预留，
不开放实际 Ticket 或 Core。详见 [25-invitation-tcp-control.md](25-invitation-tcp-control.md)。
Sprite 两套工具链独立库各 71/71（新增 11 项真实 TCP/资源回归），
旧完整 PAKE 83 项通过、0 失败、2 项既有忽略，严格 Clippy、Rustfmt、
155 文件规模及设计门禁通过。本切片仍需准确 head 跨平台 CI 与普通审查；
PR #41 原 head 495a16fc45ffb2535b103057f6f89165839820ad 的 PAKE CI
48277038515 已通过；常规 CI 48277038847 在本切片开始时尚未结束。
按用户新的连续推送要求，在同一未合并 PR 上追加独立 Core 准备提交，
不等待旧 head CI；只有最新准确 head 的 CI 与普通审查通过后才合并。

**E13.1-A2 v0.14.0 Core 准备资源所有权及真实摘要绑定切片（候选，2026-12-09）**：
独立适配器增加非默认 core-transfer 特性，消费 crate-root SendHandle API；
根 Cargo 依赖与锁文件不变。Core 新增实际导入普通文件数访问器，
TM1 在 router 启动前核对实际 manifest 根类型与准备阶段类型，拒绝不一致。
受控 prepare_file 仅接受可信本地单普通文件、显式非零字节与导入预算；
限制一个 payload file、一个接收者、TM1，禁止 ready-relative 第二期限。
每服务最多一个准备/活动/待清理 Core share，许可覆盖唯一工作线程、Core future、
实际 SendHandle、取消和 join；超时/撤销/断连不直接丢弃准备 future，
晚到 handle 必须实际 cancel，活动 share 监测原绝对期限、定向撤销及 owner.close。
通过真实 handle 的 hash、size、entry_type 和 file_count 生成摘要，
PreparedSender 与 PreparedReservation 消耗式持有原 worker/原控制连接/原授权。
不返回裸 handle 或 Ticket，不声称 stop 能抢占 Core 或任意可信回调，
也不声称 Core 的现有尽力删除语义变为硬磁盘回收保证。
Sprite Core 定向回归 9/9、独立库 Core 组合 76/76 通过；
lint-only 修订后根及独立默认/组合严格 Clippy、格式、157 文件规模、设计和 actionlint 通过。
详见 [26-invitation-core-preparation.md](26-invitation-core-preparation.md)。
本轮不等待远端 CI，仍须最新 head 原生 CI 与普通审查；
PR #41 第二个 head 1bc6b903773b29c9e417fc9f76742c8075a42c13 的扩展 PAKE CI
48281992528 已通过；常规 CI 48281992460 在下一切片开始时仍在执行。
继续在同一候选分支提交，不等待旧 CI，不放宽最新 head 合并条件。

**E13.1-A3 v0.14.0 一次性交付、实际单文件接收与签名回执切片（候选，2026-12-09）**：
仅原 PreparedReservation 可请求唯一 Core worker 序列化同一实际 SendHandle 的 Ticket，
消耗原 PAKE 应用密钥并在原 TCP 连接发送一次加密 envelope；不暴露裸 Ticket，
不接受宿主任意拼接的 Ticket，不提供第二次发放。帧种类 6 使用有界长度，
解析头部后才分配最多 4124 字节；种类 10 为固定 64 字节回执。
Core 新增 receive_expected_file 及 ReceiveFileExpectation，先校验批准的根 hash/HashSeq，
在下载载荷前强制 TM1 有界认证元数据分类，核对实际单普通文件、恰好批准字节数
（包括零字节），并在原子导出前对已缓存/下载 manifest 再验证。
接收端共享每服务一个 Core 操作许可，监测原控制连接和期限，停止时请求 watch
取消并等待实际 Core 结算。只有真实成功返回才签回执，绑定原 Context、
摘要、双方签名决策和原 envelope SHA-256；发送方验证后消费原授权，再关闭并 join
同一 provider。缺失/伪造回执消费而非重新授权；已成功导出的结果与回执状态分开返回，
不删除已提交输出、不伪造取消。仍未接入新路径的签名恢复许可或正式 CLI。
详见 [27-invitation-file-delivery.md](27-invitation-file-delivery.md)。
Sprite 最终组合 80 项通过、0 失败、1 项子进程专用忽略入口，默认独立库 71/71；
真实独立进程正常/空文件、错根/错大小、伪造/未送达回执及超长 envelope 回归通过。
根/独立库严格 Clippy、根无默认特性、格式、160 文件规模及设计门禁通过。
最新 head 完整常规及扩展原生 CI 仍需验收。本轮推送后不等待远端 CI；
下一步收敛新路径恢复许可与实际 CLI/发行集成，遵守第 0 节 v0.14.0 发行范围。

**E13.1-A4 v0.14.0 独立交互式 CLI 候选切片（候选，2026-12-09）**：
新增独立 cli-candidate 特性与 sendmer-invitation-candidate 二进制，
保留 Core 单向组合；根包、现有 CLI 和发行工作流不变。显式地址、完整可信 pin、
非零资源限额、绝对有效期、双方本地确认与原实际单文件交付闭环。
仅接受真实终端；六词隐藏输入、有界输入窗口、拒绝旧预输入、无自动批准、
不打印裸 Ticket 或底层错误。外部中断请求关闭并等待原工作结算；
真实输出提交与签名回执状态独立，固定退出码不伪造终态。
详见 [28-invitation-terminal-candidate.md](28-invitation-terminal-candidate.md)。
Sprite 严格 Clippy、3 项候选单元及 2 项进程测试、真实 POSIX 双终端烟测全部通过；
Rust 1.91 锁文件解析通过，完整 MSRV/原生 CI 与真实 Windows 控制台交互仍待验收。
仍为独立候选，不声称已进入正式 sendmer CLI 或发行资产；
下一步收敛正式单包集成与新路径签名恢复授权，保持第 0 节发行边界。

**E13.1-A5 v0.14.0 共享邀请实现与正式打包接缝（候选，2026-12-09）**：
将邀请适配器权威源码、终端交互和 EFF 词表/许可声明迁入 shared/invitation，
独立适配器保留原 crate API facade 和候选二进制入口，复用同一实现而非复制代码。
根发行包纳入共享源码及原词表；CI 核对所有已跟踪共享邀请文件均包含于 Cargo 包。
迁移不改变根依赖、CLI、Core API、协议帧、授权/配额/回执或发行版本。
修复独立接收子进程硬编码测试名随模块迁移失效的问题，使用当前模块路径派生测试名；
不延长超时，不放宽真实交付和配额断言。
当前切片只建立无反向 Cargo 依赖的源码接缝；下一切片新增根包可选邀请特性、
真实 sendmer CLI 分发及正式发行资产验收，避免公开未冻结的内部密码学 API。
详见 [29-invitation-source-sharing.md](29-invitation-source-sharing.md)。
本地完整组合库 80 项、CLI 5 项、真实双终端及根生命周期 32 项通过；
33 个共享文件打包清单完整。默认特性单独复验与最终 Clippy 因本地 I/O 等待未完成；
最新准确 head 的完整 CI 必须重新通过。上一 head 普通 CI 存在 Windows MSVC 恢复范围计数失败。

**E13.1-A6 v0.14.0 根包正式 CLI 集成切片（候选，2026-12-09）**：
根 sendmer 二进制通过可选 invitation 特性直接编译 shared/invitation 的同一实现，
不依赖独立适配器包，不公开新的 crate-root 密码学 API，不形成 Cargo 循环。
正式命令为 sendmer invite send 与 sendmer invite receive；在旧 CLI Tokio runtime、
更新检查及 tracing 初始化之前分发。保留公开 Args/Commands 类型及旧 send/receive/recv/cache
路径；未开启 invitation 时安全拒绝该命令。根默认 cli 与无默认特性保持不变，
正式 all-features 发行构建包含邀请能力；Cargo 安装已有 --all-features 路径不变。
独立 core-transfer 原特性名保留为兼容别名。共享终端实现、输入、退出码、
真实 Core 交付、回执及已有恢复安全语义不变。
根锁文件仅引入必要的已验证候选依赖，ctutils 因 crypto-bigint 要求由 0.4.3 升至 0.4.9；
回退其他无关版本升级。发行质量门禁改为 all-features Cargo package 验证，
原生 CI 验证正式二进制帮助与真实 POSIX 双终端交付；
词表署名保留在帮助及 BUILD-METADATA.txt 的新增键中，不改变两成员归档契约。
详见 [30-invitation-root-cli.md](30-invitation-root-cli.md)。
Sprite 根二进制 97 项、进程 4 项、真实 sendmer invite 双终端及严格 Clippy 通过；
实际 .crate 212 文件及包内 Rust 1.91 metadata 通过；根默认/最小实际复验和包内编译仍待完成。
新路径签名恢复授权、生产参数审查、完整原生跨平台及发行演练继续开放；
不冻结协议、更新正式版本或创建 Tag/Release。

**E13.1-A7.1 v0.14.0 正式适配器一次性签名恢复许可（候选，2026-12-10）**：
复用原候选 kind 11/12 固定 64 字节 Request/Grant 与 purpose 7/8，
绑定原 Context、摘要、双方确认、Envelope digest、恢复序号 1 及原 Request。
原 deliver() 仅接受 Receipt；明确受信本地选择 deliver_with_resume() 才允许一次请求，
在原 Registry 锁内消费许可、同一 Worker/Share/Ticket/连接/期限，
发放前后检查实际生存状态；Grant 后只允许原签名 Receipt。拒绝伪造、跨邀请、
重放、撤销、过期及未启用策略，不返还许可或产生第二次 Ticket。
接收端 Request/Grant 仅 cfg(test)；正式 CLI 行为不变，未接入第二次 Core。
A7.2 必须实现实际失败及持久缓存资格、同一 Ticket 第二次 checked Core 与撤销竞争验收，
之后才开放正式 CLI 本地恢复选择。另补 Windows 间歇恢复范围计数的脱敏诊断，
保留严格请求计数及精确缺失范围断言，未证明根因或修复。
详见 [31-invitation-resume-grant.md](31-invitation-resume-grant.md)。
Sprite 生命周期 32 项及静态门禁通过；本地编译器因文件系统 I/O 阻塞中止，
新增签名/真实控制及范围诊断尚未完整验收，当前仅为待 CI 候选。

**E13.1-A7.2 v0.14.0 接收端严格恢复资格与第二次 checked Core（候选，2026-12-10）**：
新增仅 manifest+persistent-recovery 的隐藏文档 Core evidence 接口；
第一实际 checked Core 仅接受已分类的 retryable Transferring Timeout/Failed，
拒绝取消、其他阶段及通用传输错误，不借旧重试分类绕过配额/存储错误。
原独占 lease 下实际 LocalInfo、严格 endpoint/store/cache 结算、重开后
同一真实非空未完整 missing、第二独占 lease 下再次完全一致才可恢复。
证据不可 Clone，绑定原设置/摘要及 Ticket 文本 digest，不依赖 advisory snapshot。
适配器明确 opt-in receive_file_with_resume；第一成功直接 Receipt，
失败证据及原 Request/Grant 验证后消费一次 token，第二次实际 checked Core，
继续同一 Wire/Share lease/Ticket/summary/绝对期限，监测撤销并等待真实结算。
原 CLI、直接 Ticket、默认 receive/deliver 不变；新增真实 provider 缺失范围、
缓存变化和 opt-in 一次成功回归。完整 signed grant + 两次实际 Core 及
运行中撤销/提交竞争专项仍待验收，不开启正式 CLI 恢复参数或冻结协议。
详见 [32-invitation-recovery-evidence.md](32-invitation-recovery-evidence.md)。
Sprite 生命周期 32 项、171 文件及静态门禁通过；Cargo 文件系统 I/O 阻塞，
新增 Core/适配器编译、Clippy 及真实恢复测试均待最新 CI 验收。

**E13.1-A7.3 v0.14.0 签名恢复端到端及撤销竞争（候选，2026-12-10）**：
A7.2 上一准确 head 的 PAKE 及十五个跨平台测试 job 均通过；普通 CI 唯一失败为
Rust 1.100 Clippy 两处 MutexGuard significant_drop_tightening，已独立修复并推送。
新增根二进制 test-only 真实 iroh provider throttle fixture 与独立接收子进程，
复用正式适配器 PAKE/双方批准/加密 Ticket/一次性 Grant/Receipt 及 A7.2
实际 Core evidence 两次调用。生产发送 exchange 保留原 Worker.issue_ticket、
原生存检查、回执后持有 Wire 直到真实 Worker 结算的顺序；
test-only provider 入口不进入正式 CLI 或库，不替代生产 Worker。
四场景：真实超时后 exact missing 成功恢复、Grant 前撤销、第二 data GET
实际运行中撤销、Completed 导出后 Receipt 前撤销。保留严格真实请求计数、
实际缓存重开、不同 Core session、原 Registry 终态和输出不可回滚语义。
详见 [33-invitation-resume-end-to-end.md](33-invitation-resume-end-to-end.md)。
Sprite 格式/172 文件/协议向量静态检查通过；Cargo 缓存 I/O 阻塞，
新增四项实际运行及严格 Clippy 待最新 CI。仍需 Grant 后第二调用前竞争、
生产 Worker 故障与 join 专项及正式 CLI 参数；不提前冻结协议或发布。

**E13.1-A7.4 v0.14.0 已验证 Grant 后、第二次接收前的撤销边界（候选，2026-12-10）**：
A7.3 私有 import E0603 已独立修复；修复 head 8b216b15b585f4adcb9727fdbd9ab7557bf6b4d8
的 PAKE 四项、Rust 1.91、lint 及 Linux GNU stable 实际五项 Core/四项签名恢复回归通过；
普通 CI 当时 17/20 成功，未标全矩阵通过。
新增真实已验证 Grant 后测试屏障、撤销并等待原连接及 provider 关闭，
确认第二 Core 从未开始、仅一次 data GET、保留部分缓存、无输出及 Registry Revoked。
生产入口固定 no-op，保留签名后的原 wire.boundary；五场景均核验 Started 计数。
拆分独立 provider 测试模块，保持 600/120 规模门禁。详见
[34-invitation-verified-grant-boundary.md](34-invitation-verified-grant-boundary.md)。
本地 173 文件/格式/向量静态门禁通过；直接编译仍受 Sprite 依赖读取 I/O 阻塞，
本次新增场景待最新 CI。下一切片为生产 Worker 真实恢复及资源结算验收，
之后才开放正式 CLI 恢复选项。不提前冻结协议、合并或发布。

**E13.1-A7.5 v0.14.0 生产发送 Worker 真实暂停、恢复与结算（候选，2026-12-10）**：
A7.4 provider 子模块缺少 SocketAddr 导入已单独修复；准确 head
e2e4252e6678313bf549343e804ad1309c00278b 的普通 CI 20/20、PAKE CI 4/4、
Rust 1.91、严格 Clippy 及五项真实签名恢复/撤销测试全部通过。
新增 Unix 专用真实生产 Worker 双进程 fixture，使用原 prepare_file、deliver_with_resume、
receive_file_with_resume 与真实限速，在实际传输进度后暂停本次测试 sender，
观察真实传输 Timeout 后恢复原进程以完成清理、实际 cache reopen、签名 Grant
和第二次 checked Core。要求实际文件一致、两个接收 session、原签名 Receipt、
一次发送 session、原 Registry Used、真实 join 前后资源租约计数及 sender 临时目录清理。
仅 test-only 观察计数，不替换 provider、Ticket 或生产错误，不开放新 CLI 参数。
详见 [35-invitation-production-worker-resume.md](35-invitation-production-worker-resume.md)。
本地 174 文件/格式/协议向量静态检查通过，Cargo 文件系统 I/O 阻塞；
新增 Worker 测试待实际 CI，Windows 对应故障注入及生产 Worker 定向撤销专项仍开放。
保持原 PR 候选边界，后续再完成正式 CLI、安全及发行验收。

**E13.1-A7.6 v0.14.0 生产 Worker 定向撤销与资源结算（候选，2026-12-10）**：
A7.5 准确 head 30c9c8420b0cd7010441cfa6be345bbd1c6b651b 的
普通 CI 20/20、PAKE CI 4/4、Linux/macOS 真实生产 Worker 超时恢复与 join 通过。
审查发现撤销先发 stop flag 再更新 Registry 存在 Authorized drop 先消费的竞争窗口；
改为先执行 Registry 终态，再发布 stop。迟到 Used 不发送停止信号；
其他错误保守停止，新增真实认证连接和消费后迟到撤销测试。
新增生产 Worker RevokeRunning 双进程场景，实际第二次 Core 进度超过
第一次重开已验证字节至少 256 KiB 后定向撤销原 publication，不关闭 owner；
验证原连接释放、Core Cancelled 后尚未 join 仍持有 share、真实 join 后全部归零，
两个接收 session、无输出/成功回执、实际缓存增量及原 Registry Revoked。
保持 A7.5 正常恢复场景及生产配额、期限、重试默认值；不开放正式 CLI 恢复开关。
详见 [36-invitation-production-worker-revocation.md](36-invitation-production-worker-revocation.md)。
本地格式/174 文件/协议向量通过；此前新增 fixture 的 Cargo 验证 I/O 超时退出 124，
本次修复及新测试待最新完整 CI。Windows 生产 Worker 故障注入证据仍开放，
后续推进正式 CLI 显式恢复选项、安全审查与发行验收，不提前发布。

**E13.1-A8 v0.14.0 正式 CLI 显式签名恢复选项（候选，2026-12-10）**：
A7.6 准确 head e260c0dd3f14f531bbbb2e475a4a9924a0628178 的
普通 CI 20/20、PAKE CI 4/4、实际生产 Worker 恢复和定向撤销均通过。
根正式 CLI 与独立候选共用新增 sender --allow-resume 和 receiver --resume；
接收恢复必须显式绝对 output/cache 路径及 --download-idle-timeout-ms 1000..60000，
拒绝重复、未知、缺项、角色混用。默认关闭且原默认行为不变。
恢复模式每 checked Core 仅一次 data attempt，仍依赖原严格 evidence、
一次签名 Grant、双方真实 ALLOW、原 Ticket/控制连接/截止时间和实际结算。
双方显示实际本地策略，接收端提示部分数据可能留存；缓存根先只读校验，
实际缓存由授权后的 Core 创建。无新增协议字段、依赖、锁文件或发布版本变化。
共享参数解析实际 Rust 1.91/1.99.1 各 4/4、独立严格 Clippy、
174 文件静态门禁及 PTY 脚本语法通过；新增根/候选进程及双终端回归
尚待最新完整 CI，本地整包 Cargo I/O 阻塞。
详见 [37-invitation-cli-recovery.md](37-invitation-cli-recovery.md)。
仍须补齐正式 CLI 故障恢复/拒绝许可专项证据、Windows 原生控制台、
生产参数安全审查及发行验收；不提前冻结或发布。

**E13.1-A8.1 v0.14.0 正式 CLI 故障恢复与许可拒绝（候选，2026-12-10）**：
A8 的 PR #41 已完整通过普通 CI 48470159052 20/20、PAKE CI 48470159231 4/4；
准确验收 head 1bd7f3c485230ad00f1e596aae3794c63399e72c 经 Rebase 合并至 main
c408da88a69d78386fd2f52b08a3ba557ddc24b1，Git Tree 完全一致。
本切片从该 main 开始；新增邀请 sender --max-upload-rate 复用既有 Core
payload 限速，默认关闭。恢复 receiver 新增固定脱敏 Core 尝试状态；
未允许恢复的 sender 仍在原请求头边界拒绝、未读正文或验证签名，
使用 ResumeDisabled 区分本地策略并保持退出码 4。
新增根正式入口与独立候选共享的真实 POSIX 双终端 fault smoke，
在实际部分缓存 checkpoint 后暂停/恢复原限速 sender；
要求真实 idle timeout，双方允许时两次 Core、实际输出/回执/缓存清理，
发送方拒绝时一次 Core、明确拒绝、无输出、保留失败缓存及发送临时目录清理。
快照仅用于故障调度/摘要核对，不作为恢复授权或精确 missing GET 证据。
Rust 1.91/1.99.1 独立参数测试各 5/5、独立 Clippy、175 文件/格式/
协议向量及 PTY 语法通过；整包本地 Cargo I/O 超时退出 124，
两个新增真实故障场景与完整 Clippy 待最新 CI。
详见 [38-invitation-cli-fault-recovery.md](38-invitation-cli-fault-recovery.md)。
完成后继续生产协议及安全审查、Windows 原生控制台与跨平台发行验收；
不提前冻结、更新版本或发布。

**E13.1-A9.1 v0.14.0 生产邀请安全边界审查与恢复目录隔离（候选，2026-12-10）**：
A8.1 的 PR #42 准确 head 939b4bc6dbc54da5c3faf5a0bd01f12e62e3d8dd
普通 CI 20/20、PAKE CI 4/4 成功；Linux x86_64/ARM64、macOS ARM64
真实 CLI 故障恢复及许可拒绝通过，经 Rebase 合并至 main
e98f2025589b4b62db464f8964bd8171f7932b5b，Git Tree 一致。
普通安全设计审查核对六词、PAKE/KSF、密钥/签名、固定帧、TTL、
资源与原 Grant/Receipt/实际恢复资格边界；未宣称独立密码学认证。
审查发现绝对 output/cache 仍可重叠，成功 cache 清理可能删除其中的输出；
新增统一只读路径隔离 preflight、已有祖先 canonical/缺失 suffix、
路径证据消费复核、实际 checked TM1 导出前按原 lease cache root 复核。
拒绝相同/嵌套/已有别名重叠及 ParentDir；Windows/macOS 保守折叠大小写。
原直接 Ticket 行为不变；不防御恶意本地进程并发路径替换。
独立路径测试 Rust 1.91/1.99.1 各 3/3、参数各 5/5、路径 Clippy、
176 文件/格式/协议向量及 PTY 语法通过；新增 Core/终端测试待最新 CI，
本地整包 Cargo I/O 超时 124。详见
[39-invitation-security-boundaries.md](39-invitation-security-boundaries.md)。
资源压力、剩余安全审查、Windows 原生控制台及发行演练仍开放；
不提前冻结协议、更新版本或发布。

**E13.1-A9.2 v0.14.0 真实邀请资源压力与服务槽位复用（候选，2026-12-10）**：
A9.1 的 PR #43 准确 head ccecec2bad984473370b60cc240c257ece9ec38c
普通 CI 20/20、PAKE CI 4/4，Linux/macOS 目录别名及终端、
Windows MSVC 目录隔离和大小写测试通过，经 Rebase 合并至 main
d8a51eb8928c2f739081045fa3b651610ce7d999，Git Tree 一致。
新增四项真实回环 TCP/PAKE/Core 资源压力回归：4 connection/2 KSF
联合饱和与额外拒绝、接收 KSF 耗尽在 Hello 前关闭、单邀请五次真实
失败后的第六次准入限流且其他邀请正常、真实 share 饱和拒绝第二
文件准备且无 Core 事件，原 Worker 实际 join 后可复用。
严格核对拒绝后的真实资源计数、恢复认证、撤销/owner close 后 join
及实际 Core 终态。只改测试与文档，不改生产限额、密码参数、协议或依赖。
Sprite Rust 1.91/1.99.1 生命周期各 32/32、177 文件/格式/向量通过；
新增真实压力测试待最新 CI，本地 Cargo I/O 超时 124。
详见 [40-invitation-resource-pressure.md](40-invitation-resource-pressure.md)。
下一切片 A9.3 为生产弱网压力及协议剩余边界，之后 Windows 原生控制台
和跨平台发行演练；不提前冻结协议、修改版本或发布。

**E13.1-A9.3a v0.14.0 生产邀请独立控制 TCP 弱网与断连（候选，2026-12-10）**：
A9.2 的 PR #44 准确 head e062189a9c66d2ac0a5d2832696b7f89c3bd18f4
普通 CI 20/20、PAKE CI 4/4、Linux/macOS 真实四项资源压力均通过，
经 Rebase 合并 main 9a45dde88eb032d38a2e8d0cfbfaa5a2e969a4a4，Git Tree 一致。
已有直接 Ticket UDP opt-in fixture 和全进程暂停测试不能替代
独立控制/数据平面故障证据。
新增 stdlib 回环 TCP fixture，IPv4 监听与原 IPv6 sender 同一数值端口，
保持 Offer/可信 pin/加密 Envelope/Ticket 原字节，不转发或改写 QUIC 数据。
小块写入延迟、可观测 receiver→sender 暂停和真实 TCP EOF；
根正式及独立候选 POSIX 双终端新增两场景：原 QUIC 完成时延迟签名 Receipt，
发送端保持等待直至真实回执验证；实际部分接收时断开控制 TCP，
双方失败、一次 Core、无成功回执/导出、保留部分缓存及发送资源清理。
本地实际 TCP 自检 5/5、历史 A6 二进制真实认证及文件交付兼容性、
178 文件/协议向量/语法检查通过；新准确 head 两个场景仍待完整 CI。
仅测试与文档，不改生产协议、限额、密码参数、依赖、锁文件或版本。
详见 [41-invitation-control-network.md](41-invitation-control-network.md)。
下一切片 A9.3b 为独立数据 QUIC 故障，后续 Windows 原生控制台与发行验收；
不提前冻结或发布。

**E13.1-A9.3b v0.14.0 生产邀请独立 QUIC 数据链路弱网验收（候选，2026-12-10）**：
A9.3a PR #45 准确 head 1edc615c3a988d0cdcd747f949ff481e72b0365c
普通 CI 20/20、PAKE CI 4/4、Linux x86_64/ARM64/macOS ARM64
实际控制 TCP 延迟及断连均通过，Rebase 合并 main
2b1e5c455d8803d6c867c90363a3cd076e991c28，Git Tree 一致。
新增 Linux 双独立 network namespace、专用 veth/netem，
实际控制 TCP 通过不同 namespace 的 loopback socket 字节透明转发，
原 QUIC Ticket 与协议不变、无主机网络故障；应用进程以非 root 及
无 capability 方式运行。新增当前 CLI 双向 25 ms/5% 实际随机 loss、
部分传输后双向 100% loss 4 s 再恢复及一次签名恢复测试，核对
真实 qdisc packet/byte/drop、实际输出/回执/缓存/资源结算。
Sprite 实际 UDP 延迟/断网及独立 TCP 自检通过；历史 A6 CLI 实际
4 MiB+13 交付兼容性通过，最终 sender 162、receiver 75 drops；
该证据非当前新 head 的恢复运行验收。
选择仅在现有 Linux GNU stable CI 新增有界真机专项，不静默 skip；
180 文件/格式/向量/语法通过，最新完整 CI 及两项新运行仍待验收。
不修改生产协议、依赖、锁文件或版本。详见
[42-invitation-quic-network.md](42-invitation-quic-network.md)。
下一步继续剩余生产安全边界、Windows 原生终端与发行验收；
其他系统和跨设备的独立数据故障仍有证据缺口，不提前发布。

**E13.1-A9.3b 独立 QUIC 断网恢复修复（候选，2026-12-10）**：
PR #46 首个准确 head 6a9f17a9e08c5174ed8e3c99a1181f63a779722c
普通 CI 19/20、PAKE CI 4/4；当前正式 CLI 25 ms/5% loss 实际通过
（发送 112、接收 65 drops），4 秒独立数据断网恢复接收退出 4，原日志
不足以确认唯一根因。审查发现本地 endpoint 关闭不等于原发送 provider
已收到 ConnectionClosed；若旧连接仍占唯一槽，立即启动恢复可能被拒绝。
新增真实 provider capacity 只读观察、原签名请求验证及消费后等待原
Worker 的实际槽位释放再发 Grant；持续检查原 control/stop/revoke/deadline，
不扩大 max_receivers=1、不提早释放旧连接、不重发许可、不延长期限。
新增实际 QUIC slot 观察和事件通道容量回归、脱敏 enum 错误诊断及
故障 fixture 摘要，严格验证一次 Request/Grant/Receipt 实际控制字节增量。
本地格式/180 文件/协议向量/真实隔离网络自检通过，整包 Cargo I/O
超时 124；最新完整 CI 与实际断网恢复待验收。详见
[42-invitation-quic-network.md](42-invitation-quic-network.md) 第 4 节。
不提前合并、冻结协议或发布。

**E13.1-A9.4 v0.14.0 签名恢复许可等待期间的安全边界（候选，2026-12-10）**：
A9.3b 的 PR #46 准确修复 head bdbcec2c4db596b46dcf043200ccf3a0d451ddb3
普通 CI 20/20（原两个平台失败作业同 head 复验通过）、PAKE CI 4/4，
Linux stable 真实独立 QUIC 25 ms/5% loss 与四秒断网签名恢复、
控制流 (146,73) 及实际文件/资源结算通过；Rebase 合并 main
4e1ebb7bc7b993b3231b32b3fec6b5a95c7f68af，Git Tree 一致。
新增原生产 Worker busy-slot 专项，独立真实接收进程在实际 partial
Core 仍持有数据连接时刻意签名请求，验证 sender 真实观察旧连接槽仍忙
且未发 Grant，随后分别验证实际 release、revoke、TCP EOF、原 TTL
expiry；严格核对原终态、无导出/二次 Core、实际 join 和资源归零。
仅 cfg(test) 只读观察位与测试，不改生产授权、限额、协议、密码参数、
依赖、锁文件或版本。Rust 1.91/1.99.1 生命周期各 32/32、181 文件/
格式/协议向量通过；整包本地 Cargo I/O 超时 124，新增场景待完整 CI。
详见 [43-invitation-grant-slot-boundaries.md](43-invitation-grant-slot-boundaries.md)。
继续剩余普通安全审查、Windows 原生控制台与五目标发行验收，
不提前冻结协议或发布。

**E13.1-A10 v0.14.0 Windows 原生控制台交互验收（候选，2026-12-10）**：
A9.4 的 PR #47 准确 head 723234a5acb632ea34449c792de7e9b15dd46d1b
普通 CI 20/20、PAKE CI 4/4，真实连接释放/revoke/TCP EOF/expiry
四场景通过，经 Rebase 合并 main f35cefb57d2c02ddc3983eb5ae518fd26ea9bcd6，
Git Tree 一致。新增 Windows 系统 ConPTY/STARTUPINFOEX native console
fixture，独立 in-console observer 使用 GetConsoleMode 验证原真实
CLI 的 stdin/stdout/stderr 模式恢复，专用 kill-on-close Job Object
回收实际子进程；隐藏输入、双边批准、普通/空文件、单方/双方 opt-in、
拒绝/错误 pin/code、取消/过期、缓存隔离与大小写路径。
现有 MSVC/GNU stable 与独立候选 Windows job 新增必执行 native smoke，
不跳过现有 POSIX/独立 QUIC 门禁。仅测试与 CI，不修改生产行为、
协议、依赖或锁文件。本地 Python AST、VT 字节检查、实际网络夹具、
历史 POSIX CLI 兼容性及 183 文件/格式/协议向量通过；
无 Windows 内核，最新真实 native console 待远端验收。
详见 [44-invitation-windows-console.md](44-invitation-windows-console.md)。
完成后汇总剩余普通安全审查、进入五目标无上传发行演练及版本收敛；
不提前冻结、创建 Tag 或 Release。

**E13.1-A11.1 v0.14.0 最终安全审查：发送资源严格结算（候选，2026-12-10）**：
A10 PR #48 准确 head f62436dc4994a4e1582e4025808b7cb64f825753
普通 CI 20/20、PAKE CI 4/4、Windows MSVC/GNU 与独立候选真实
原生控制台交互全部通过，Rebase 合并 main
0d33c6c1d99526fbaa303b6e13d70d44e383ea4f，Git Tree 一致。
审查发现旧 sender cleanup 仅记录目录删除错误并返回路由关闭结果；
邀请 Worker 不应把该情况报告为完整结算成功。
新增 checked close/cancel 组合接缝，路由关闭与实际目录删除均须
成功，失败固定 Internal/Finalizing Failed、原 Worker.join 关闭
budget；保持原公开直接 Ticket 关闭行为、NotFound 幂等和原关闭期限。
新增两个实际 Core/文件系统清理错误回归；Rust 1.91/1.99.1 的
独立实际 NotADirectory 探针与 183 文件/格式/向量通过，完整新
Core 运行待最新 CI。上游 store.shutdown 日志型错误边界不变。
详见 [45-invitation-checked-settlement.md](45-invitation-checked-settlement.md)。
下一步收敛安全证据，统一版本与双语说明，五目标无上传发行演练；
正式 Tag 尚不存在，immutable release 设置仍需有权核验，不提前发布。

**E13.1-A11.2 v0.14.0 版本收敛与五目标无上传发行演练（候选，2026-12-10）**：
A11.1 PR #49 准确 head 1429ecf7fe4a9247e825af1dd5b6274afe70945d
普通 CI 20/20、PAKE CI 4/4、实际 checked close/cancel/弱网回归通过，
Rebase 合并 main 0eb797d2fc8fbe033cae37d07e9a9d0c2842b178，Git Tree 一致。
根版本及三个锁中本地 sendmer 统一 0.14.0，第三方依赖保持不变；
双语 README/发行说明和准确 commit 无 tag 说明生成，安装示例明确待正式
Release 后使用。新增只读 release-rehearsal workflow，确切 SHA 的五目标
原构建/归档/Syft/SHA-256/SBOM 命令同正式 release，归档实际 version/help、
Linux ARM64 cross+QEMU、crate dry-run、无外部资产上传。
Cosign 3.1.4 一次性本地 key、空签名配置及信任根，真实本地 archive/SBOM/
SLSA v1 proof 与篡改拒绝，不作正式 OIDC/透明日志/安装验收。
本地实际无网络 Cosign 合成资产、三个 locked metadata、actionlint、
186 文件/格式/协议、版本/发行说明及五目标资产契约通过；
最新常规/PAKE CI 和无上传演练 8 个作业仍待验收。
首轮准确 head 77e349d593daa8f0dd7384bf7be0d657152becc2 普通 20/20、
PAKE 4/4，crate dry-run 及 Linux 双目标/macOS 实际归档、本地信任通过；
Windows 双目标仅因共享 metadata CRLF 残留失败，汇总门禁失败。
原命令实际 CRLF 复现后同步修复正式/演练打包，要求完整 4 行 LF metadata
和完整 NOTICE；原正式签名、安装器、依赖及版本不变。新 head 待三套 CI。
详见 [46-v014-release-convergence.md](46-v014-release-convergence.md)。
不提前创建 Tag/Release；正式 immutable 设置、发布授权及正式资产签名/
provenance/安装仍是独立门禁。

T13.1 输入评估见 [`04-text-batch-input-evaluation.md`](04-text-batch-input-evaluation.md)。当前
已冻结 UTF-8 字节规则、链接处理、`shared-text.txt` 映射、批量 TM1 复用、历史脱敏和验收条件。
1 MiB 单条文本候选上限仍需安全评审和真实窗口性能测试后冻结。

I13.1 互通与移动端评估见 [`05-interoperability-mobile-evaluation.md`](05-interoperability-mobile-evaluation.md)。
当前结论是先做 LocalSend discovery 只读适配器和 QR 回退，移动端先验收前台单次传输。完整
LocalSend transfer、移动端后台恢复和跨平台发布仍需独立立项与真实设备矩阵。
A13.1 局域网发现适配器评估见 [`06-local-discovery-adapter-evaluation.md`](06-local-discovery-adapter-evaluation.md)。
首批候选范围为 IPv4 multicast、HTTP 回退、手工地址和 QR，安全评审和真实设备矩阵通过后再进入实现。

E13.1 指纹向量和 CI 校验步骤已由 [GitHub Actions run 47930605161](https://github.com/bruceblink/sendmer/actions/runs/47930605161)
回读通过，运行提交为 `d7213e6`。Windows MSVC/GNU、Linux x86_64/ARM64、macOS ARM64 和
Rust 1.91 API contract 作业均完成；macOS ARM64 nightly 重跑也已纳入该次结果。

## 2. 产品边界与当前基线

当前核心发布基线为 `sendmer v0.13.0`。tag `v0.13.0` 指向 `198d650`，Release workflow
`45837190246` 已完成构建和发布，crates.io 可解析 `sendmer 0.13.0`。`AlterSendmer v0.8.0`
使用固定版本 `sendmer = "=0.13.0"`。本项目提供一次性的点对点文件传输。接收方持有有效传输票据即可请求内容，
因此用户应通过可信渠道分享票据。

核心传输层负责：

- 基于 iroh、TLS 和 QUIC 的直连、NAT 穿透与 relay 回退。
- 文件和目录的导入、请求、重试、超时、原子导出、路径安全及清理。
- `SendHandle`、receive 取消、结构化错误、版本化事件和 JSON Lines 输出。
- sender 共享上传限速和可选持久接收缓存。

历史发布事实：`sendmer v0.10.0` 的 tag 指向 `fe1f475`；`AlterSendmer v0.6.0` 的 Release
workflow `32866559790` 已完成三个平台打包、签名、SBOM、provenance、更新清单和 checksum，
共上传 23 个资产。`sendmer v0.11.0` 已于 2026-10-09 发布，tag 指向
`afb449069155d7d8b661f5f3a84ff1dfc573b54a`；GitHub Release 工作流 `37939914533` 全部成功，
发布页上传 36 个归档、checksum、SBOM、Sigstore 签名和 provenance 资产，crates.io 已可解析
`sendmer 0.11.0`。`AlterSendmer v0.7.0` 已完成该核心版本的桌面适配和三平台发布。
`v0.7.1` 修复 macOS 图标，核心依赖继续使用 `sendmer 0.11.0`。当前 release 和 CI 的 macOS
目标只保留 ARM64，安装器、资产检查和相关文档必须保持相同约束。

核心传输层不负责：

- GPUI 状态、语言、主题、历史、系统文件选择器和应用更新。
- 账号、云端文件托管、多租户控制面、后台同步服务或自建 relay 运维。
- 在没有明确 backpressure 设计前伪造接收端下载限速。

## 3. 总体架构与依赖方向

```mermaid
flowchart LR
    subgraph Consumers["正式消费者"]
        CLI["sendmer CLI"]
        GUI["AlterSendmer Desktop"]
        LIB["Rust library consumer"]
    end

    subgraph Core["sendmer Core"]
        API["公开 API\nOptions / Handles / Errors"]
        EVT["事件信封\nJSON Lines / EventEmitter"]
        SEND["发送状态机"]
        RECV["接收状态机"]
        STORE["临时存储与持久接收缓存"]
        EXPORT["staging 与原子导出"]
    end

    NET["iroh / TLS / QUIC / Relay"]
    PEER["远端 sendmer peer"]
    FS["本地文件系统"]

    CLI --> API
    GUI --> API
    LIB --> API
    API --> SEND
    API --> RECV
    SEND --> EVT
    RECV --> EVT
    SEND --> STORE
    RECV --> STORE
    RECV --> EXPORT
    SEND <--> NET
    RECV <--> NET
    NET <--> PEER
    FS --> SEND
    STORE --> EXPORT
    EXPORT --> FS
```

依赖方向只能从消费者指向公开 API。AlterSendmer 不得依赖 iroh 内部类型、缓存布局、Router
或临时目录；sendmer 也不得反向依赖 GPUI。跨项目发布依赖必须使用 crates.io 上的 sendmer
版本号，不使用本地 path、Git revision 或提交哈希作为发布依赖。

## 4. 已冻结的核心接口约定

### 4.1 生命周期、取消与资源所有权

- `SendHandle` 是发送会话的 opaque 所有者，负责 `status`、`cancel` 和 `close`；兼容用旧 API
  不应成为新消费者的首选。
- `SendHandle::cancel` 是主动撤销：它先唤醒并停止 provider，再关闭 router，因此旧 Ticket
  只在 router 存活期间有效；Ticket 是 bearer capability，不代表账号、持久 ACL 或撤销列表。
- sender 关闭时依次停止 router/progress/store，释放文件句柄后再删除临时目录。
- receive 取消、失败和成功都必须有单一终态；清理失败保留原始业务错误并附加清理上下文。
- 单个接收方完成或中止不会终止整个 sender 会话，CLI 默认持续共享到用户主动停止。

### 4.2 接收、路径和数据完整性

- 下载阶段在同一次 receive 中复用已验证范围，并按策略重连；连接、元数据和下载空闲超时均
  可配置，未配置时保持底层默认行为。
- 导出先写入输出目录内的 staging，确认全部 `Done` 后再提交最终根；流提前结束视为失败。
- 冲突策略固定为 `fail`：已有文件、目录或符号链接不覆盖、不合并、不自动重命名。
- 导出提交使用平台 no-replace 原语；路径 traversal、绝对路径、symlink 逃逸和多顶层根均拒绝。
- 当前 collection 只表示常规文件。空目录、空子目录和符号链接在发送端明确拒绝，不静默丢失。

### 4.3 上传速率上限

- `SendOptions::max_upload_rate_bytes_per_sec` 和 CLI `--max-upload-rate` 接受非零 bytes/s；未设置
  表示不启用 throttle 路径。
- provider 的 throttle 事件按实际 chunk `size` 在一个共享时间线中调度，所有接收方共享同一
  sender 总上限。
- 限速只覆盖文件 payload，不承诺包含 Bao、QUIC 或 relay 开销；拥塞、磁盘和对端速度可以让
  实际吞吐低于配置值。
- 本版本不提供每个 peer 独立配额、运行中动态调速或接收端 sleep 限速。

### 4.4 事件信封与结构化错误

事件 schema `1` 的稳定字段如下：

| 字段 | 规则 |
| --- | --- |
| `schema_version` | 固定为 `1`，它不是 crate 版本 |
| `session_id` | 独立随机 128 位标识，不从 ticket、hash 或网络身份派生 |
| `sequence` | 每个会话从 `1` 严格递增，消费者以它判断顺序 |
| `timestamp_ms` | Unix epoch 毫秒，仅用于展示和跨进程关联 |
| `role` | `sender` 或 `receiver`，同一会话固定为首条事件的角色 |
| `phase` | `preparing`、`connecting`、`metadata`、`transferring`、`exporting`、`finalizing` |
| `event` | `started`、`progress`、`file_names` 或唯一终态 |

`completed`、`failed`、`cancelled` 三种终态互斥且只发出一次。公开错误码包括
`invalid_input`、`connection_failed`、`timeout`、`remote_rejected`、`transfer_interrupted`、
`target_conflict`、`filesystem` 和 `internal`。事件不得包含完整 ticket、绝对路径、私钥、
relay token 或底层连接标识。`file_names` 只能携带使用 `/` 分隔的相对逻辑路径；空组件、`.`、
`..`、绝对路径、Windows 驱动器限定路径（drive-qualified path）和反斜杠名称会在事件发射、
反序列化或 JSON 序列化前拒绝，拒绝信息不回显原始名称。核心 tracing 的失败与清理诊断只记录
稳定的阶段、错误类别、重试属性和尝试次数，不记录源路径、输出路径、ticket 或底层连接错误文本；
发送模式、规模和进度等非敏感运行元数据可以保留。

### 4.5 持久接收缓存

- 未显式配置缓存时使用进程级临时 store，结束后清理；显式启用时按内容 hash 和 blob 格式
  选择缓存条目。
- `manifest.json` 只保存布局/schema 版本、缓存键、创建或刷新时间和 TTL；不保存完整 ticket、
  发送方地址、最终绝对路径或 GUI 历史。
- 同一条目使用非阻塞排他锁；缓存根维护锁和条目锁遵循固定顺序，进程崩溃后由操作系统
  释放句柄。
- 失败、超时或取消后保留已验证数据；后续进程通过 `local().missing()` 请求缺失范围；成功
  原子导出后删除对应条目。
- prune 只删除已过期、schema 已知且未被占用的条目；活动、损坏、未知或未来 schema 数据保留。
- `recovery.json` 是 schema 1 的辅助记录，绑定缓存键、更新时间、传输总字节数和
  RecoverySnapshot。区间坐标按根 hash sequence、collection metadata、各子 blob 的顺序展开，
  使用实际缺失 BAO chunk 的补集，末块裁剪至已验证尺寸；processed_bytes 仅是进度记录。
  旧快照仅在 TTL、角色、键、schema、范围和终态有效且范围仍被当前 store 覆盖时作为可信摘要。
  恢复请求始终由 iroh store 生成，不根据快照跳过数据。新接收生成新事件会话 ID。
- 快照最多 1 MiB、8192 个区间；周期检查点约每秒一次，并在重试和终态时刷新。
  条目锁内同目录临时文件同步后原子替换，Unix 额外同步目录；不保证所有平台断电持久性。
  不支持的快照 schema 保留至条目正常清理，损坏的受支持快照可重建，快照错误不删除 blob。
  环境变量 `SENDMER_DISABLE_RECOVERY_SNAPSHOT=1` 禁用快照读写，不禁用持久缓存。
- 跨进程恢复仍要求有效 ticket；存在缺失数据时需要可重新连接的发送端。已完整缓存可以重新导出，
  但不提供任意内容的离线下载或永久会话。

## 5. 已完成版本与跨项目对齐

| 核心版本 | 已完成能力 | 对应桌面版本 |
| --- | --- | --- |
| `v0.6.0` | 原子导出、no-replace、数据重试/超时、路径与清理基线 | 早期 GPUI 主线 |
| `v0.7.0` | `SendHandle`、receive 取消、sender 共享上传限速、基础 JSON 事件 | `AlterSendmer v0.3.0` |
| `v0.8.0` | 版本化事件信封、严格序号、单终态与结构化错误 | `AlterSendmer v0.4.0` |
| `v0.9.0` | 持久接收缓存、TTL/prune、跨进程中断与发送端重启恢复 | `AlterSendmer v0.5.0` |
| `v0.10.0` | 会话生命周期与资源上限、TM1 manifest、供应链证明和六平台发布覆盖 | `AlterSendmer v0.6.0` |
| `v0.11.0` | 事件流角色一致性校验、CLI 短帮助分层和依赖安全补丁 | `AlterSendmer v0.7.0`、`v0.7.1` |
| `v0.11.1` | 缓存动态配额检查、句柄导入、准备阶段取消和导出路径安全修复 | 待桌面适配 |
| `v0.11.2` | 修复 macOS ARM64 GitHub runner 标签并恢复完整发布矩阵 | 待桌面适配 |
| `v0.13.0` | 统一事件状态机、持久恢复快照、真实模块边界、可选 feature 和 crate-root API | `AlterSendmer v0.8.0` |

`AlterSendmer v0.6.0` 使用 `sendmer = "0.10.0"`，只映射公开配置、事件和结构化错误：上传
上限以 MiB/s 输入后转换为 bytes/s；持久缓存默认启用并提供 `1 / 7 / 30` 天新条目 TTL 和安全
prune；会话过期、接收方上限和 TM1 通过公开选项与结果展示。缓存格式、锁、恢复状态机、manifest
解析和实际限速器仍只由核心传输层维护。桌面端发布遵循第 8 节的跨项目顺序，不使用本地 path
或 Git revision 绕过正式版本。

## 6. v0.10.0 已完成范围与验收

`v0.10.0` 已完成设计评审、实现、独立测试和正式发布。以下记录冻结范围与验收边界；不把
协议、GUI 或服务端架构追加到已发布版本。

### M10.1 会话控制与规模边界

- `SendOptions::max_receivers` 与 CLI `--max-receivers` 已实现同时活动 provider 连接数上限；默认不限制，断开连接会释放名额，超限连接由 provider 层拒绝。
- `SendOptions::max_files` 与 CLI `--max-files` 已实现普通文件数量上限；默认不限制，目录超限会在网络和临时存储初始化前以 `InvalidInput` 拒绝。
- `SendOptions::max_total_size_bytes` 与 CLI `--max-total-size` 已实现普通文件总 payload 大小上限；默认不限制，文件长度总量超限会在网络和临时存储初始化前以 `InvalidInput` 拒绝。
- `SendHandle::cancel` 的主动撤销和旧 Ticket 失效已有本地回归；`SendOptions::session_lifetime` 与
  CLI `--session-lifetime-seconds` 已实现 ready 后固定生命周期、`Expired` 状态和不可重试超时事件，
  不改变现有 Ticket 的 bearer capability 兼容性；设计与边界见
  [`V0_10_SESSION_LIFETIME_DESIGN.md`](V0_10_SESSION_LIFETIME_DESIGN.md)。
- `SendOptions::max_import_memory_bytes` 与 CLI `--max-import-memory` 已实现导入工作集预算；它限制并行
  导入任务估算的普通文件字节，不伪称为进程 RSS 或操作系统硬内存上限。大文件和大目录基准已记录在
  [`V0_10_SCALE_BENCHMARK.md`](V0_10_SCALE_BENCHMARK.md)。
- 已补两个真实并行接收方共享总上传上限的本地 E2E；sender 关闭会立即唤醒并终止尚未放行
  的限速等待；relay-only 与弱网重启 smoke 均已提供显式 opt-in 测试。

验收：控制操作有稳定 API/错误码；现有 ticket 默认行为兼容；资源上限不会破坏取消、清理或
多接收方状态；基准结果记录环境并避免把网络抖动写成严格单点时序断言。

### M10.2 文件系统语义与 manifest 演进

- TM1 版本化传输清单已冻结术语、wire schema、路径编码、元数据边界和旧 Collection V0
  兼容规则，详见 [`V0_10_MANIFEST_DESIGN.md`](V0_10_MANIFEST_DESIGN.md)。
- `--manifest` 与 `SendOptions::manifest_mode` 已提供显式 opt-in：使用保留 Collection 条目
  携带 TM1 JSON，接收端自动识别并在 staging 中还原空目录、普通文件、POSIX mode/Windows
  read-only 属性和修改时间；旧 file-only collection 仍保持默认。
- TM1 对路径、payload 映射、重复项、未来 schema 和目录/文件冲突执行 fail-closed 校验；Unix
  非 UTF-8 组件使用 `unix_bytes_hex`，无法安全 materialize 的目标平台拒绝而不替换名称。
- 符号链接默认继续拒绝；只有威胁模型、目标平台语义和安全导出策略明确后才考虑 opt-in。
- 保持旧 file-only collection 可读取，并提供明确的 schema 迁移和不支持错误。

验收：Windows UTF-8 round-trip 和空目录 fixture 已通过；manifest JSON、恶意路径、未来 schema、
文件/目录冲突、Unix 非 UTF-8 文件名、Unix mode 和跨平台时间戳均有测试。CI 的原生矩阵覆盖
Linux、macOS、Windows（MSVC/GNU），并将真实权限/时间戳与原始名称检查作为发布前检查；当前
开发机已完成 Windows 与 WSL Linux 全量测试，macOS 结果仍以对应 runner 的 CI 记录为准。
失败或冲突时仍无半导出和越界写入。

### M10.3 供应链与平台覆盖

- Release 资产的签名、SBOM 和构建 provenance 约定已冻结，详见
  [`V0_10_RELEASE_PROVENANCE.md`](V0_10_RELEASE_PROVENANCE.md)，并已接入 release workflow：每个
  target 在上传前生成 SPDX SBOM、archive/SBOM Sigstore bundle 和 GitHub provenance bundle。
- Unix 与 PowerShell 安装器在解压前下载并校验 checksum、签名 bundle 和 provenance 文件；缺失
  `cosign` 或任一信任材料为空时 fail closed。
- CI native acceptance 已覆盖 Linux x86_64/ARM64、macOS ARM64 和 Windows MSVC/GNU；
  release workflow 仍保留 Linux/macOS ARM64 的交叉构建与资产发布矩阵。
- 保持 release workflow 可重入：同一 tag 重跑时更新 Release 正文，不制造重复资产或版本。

验收：签名与校验失败均 fail closed；SBOM/provenance 可由发布 tag 追溯；所有资产名、checksum、
安装器选择规则和 CI native platform matrix 均有自动化测试。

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
