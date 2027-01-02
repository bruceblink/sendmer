# 06 E13.2 安全邀请能力扩展

[返回主线索引](../MAINLINE.md)

状态：E13.2-A/B/C 已完成研发验收，当前执行 E13.2-D。进入条件为 05 验收和现有 E13.1 回归通过。目录邀请复用 Core 的直接 Ticket 传输能力，并要求双方批准同一份目录摘要。

## 顺序与退出证据

- [x] E13.2-A：目录邀请的威胁模型、版本/协商兼容、摘要表示、文件和元数据边界、许可作用域与过期、无效输入处理。候选设计见 [53-e132-directory-invitation-threat-model.md](../53-e132-directory-invitation-threat-model.md)，审查记录见 [54-e132-directory-invitation-review.md](../54-e132-directory-invitation-review.md)。未审查前不改生产协议。
- [x] E13.2-B：真实 TM1 根、文件数、总 payload 字节和清单身份与双方批准绑定。不能用宿主拼接任意 Ticket 替代已批准 Core 结果。设计有界元数据开销及精确配额。早期基线测试曾确认旧单文件入口在 Core 准备前拒绝目录输入；此为历史边界，固定单文件 <code>FileSummary</code> 协议保持不变。提交 48dfc61 的普通 CI 48789854757 和 PAKE CI 48789854923 均成功。摘要候选格式见 [55-e132-directory-summary-candidate.md](../55-e132-directory-summary-candidate.md)，提交 6b517cc 的摘要契约测试和完整 CI 48799752609 已成功。根侧摘要候选提交 eb865f4 的普通 CI 48843942226 已成功。Core 同源摘要切片已保存根类型、条目数、文件数、总 payload 字节、清单字节数和 SHA-256，并由 <code>DirectorySummary::from_handle</code> 绑定 Core collection 根 hash。目录摘要共享模型已固定为 99 字节，并通过版本、长度、数量关系和四项本地配额的负向测试。目录确认路径已验证发送方和接收方的同摘要视图、双方批准和一次性授权。Core 目录准备路径已通过真实目录、空子目录、文件数、总字节和清单身份测试。目录交付已通过真实跨进程发送、Ticket 根 hash 核对、TM1 接收和签名回执测试。提交后的普通 CI 48872167460 和 PAKE CI 48872167556 均成功。目录范围恢复和后续 E13.2-D 行为仍未完成。
  - 接收端摘要核对切片使用实际 iroh 传输验证七种摘要字段不一致的情况。Core 在批量文件下载前返回 `remote_rejected`，输出目录无新增文件；已有长度验证探测可能读取子 Blob 末块，不等同于零 payload 字节。使用完整缓存时，错误摘要同样被拒绝，正确摘要可以导出并清理缓存。候选在 Windows MSVC 上通过两项 Core 专项测试、三项跨进程目录邀请测试及全功能工作区测试。当时仍需主线验收；最终记录见下文。
  - 2026-12-12：当前已合并基线 9cdb16c8fc6d94001b8f3cce7a2cb6b40d8cce5f，常规 CI 48933492078 在一次未改代码的 Windows MSVC stable 复验后 20/20，PAKE 48933492010 4/4。保留首次控制台提示超时及未确定根因，不能以复跑宣称已修复。
  - E13.2-B 证据切片见 [56-e132-directory-provider-preflight.md](../56-e132-directory-provider-preflight.md)：实际 provider GET 分类、五项负向阶段及一项正向完整交付；保留缓存复验、原始单文件授权门禁和失败时双端脱敏诊断。PR #62 已合并，随后 PR #63 修复测试依赖并完成最终验收。
  - 2026-12-13：主线普通 CI 48965871060 通过、PAKE 48965871099 因共享目录 metadata 测试缺少直接 `filetime` dev-dependency 编译失败。PR #63 仅修正独立适配器 manifest 和 lockfile；候选常规 CI 49044177258 20/20、PAKE 49044177154 4/4，Rebase 合并为 `c67b078c43b0541f42bcc851f2ff9e328b1cd519`，Git Tree 与候选一致。合并后常规 CI 49047205047 20/20、PAKE 49047205067 4/4。准确候选与独立主线 Linux GNU stable 日志均实际执行两项 directory::wire 测试；主线 Windows MSVC stable 同样通过。独立 Core 组合 Linux stable 100 通过、1 既有辅助测试忽略。现有摘要及配额合同保持不变，E13.2-B 按 [56 最终验收](../56-e132-directory-provider-preflight.md#5-最终验收与阶段退出) 退出。
- [x] E13.2-C：目录接收与保存功能完善。用户目标：完整接收多层目录和空目录，保留文件属性及修改时间，核对接收内容，防止覆盖已有文件和目录，避免保存失败后留下不完整的目标目录。配套技术验收：真实目录传输组合、TM1 可移植元数据、冲突/no-replace、无半导出、路径 traversal 和符号链接拒绝；发送前检查与安全导入仍属于本阶段，不改变阶段 ID、执行顺序或退出条件。当前已通过真实跨进程目录交付验证嵌套空子目录、空目录的 TM1 输出、签名回执，以及已有目标目录拒绝替换并保留原内容。PR #63 最终主线还验证了文件与空子目录的可移植权限、mtime。PR #65 已完成来源符号链接拒绝与双方资源计数回归，候选及独立 main CI 均为 20/20 和 4/4；见 [57](../57-e132-directory-source-rejection.md)。PR #66 已完成有界 TM1 扫描拒绝静态无效来源及实际导入复验，候选与独立 main CI 均 20/20、4/4，见 [58](../58-e132-tm1-source-preflight.md)。PR #68 已完成真实多层目录、空子目录、零字节文件、内容/元数据与完整输出树的组合验证、已有目标保护及口令提取缺陷修复；修订候选与独立 main 常规 CI 均 20/20、PAKE 4/4，见 [59](../59-e132-directory-receiving-saving.md)。PR #69 使用真实 Provider 验证十类无效清单、元数据拒绝及精确 GET 边界，候选与独立 main 常规 CI 均 20/20、PAKE 4/4，见 [60](../60-e132-invalid-directory-manifest.md)。PR #70 使用测试专用回调在首文件实际写入并检查长度后创建后续目录冲突，验证失败终态、无半保存、完整缓存离线重新保存及清理；候选与独立 main 常规 CI 均 20/20、PAKE 4/4，见 [61](../61-e132-directory-save-failure.md)。按 [62](../62-e132c-exit-e132d-plan.md) 汇总并完成本阶段研发验收；不宣称所有磁盘故障、平台路径别名、缓存及文件系统竞争已覆盖。保持原始直接 Ticket、单文件邀请、TM1 及默认 CLI 不变。
- [ ] E13.2-D：目录传输取消与恢复功能完善。按 [62](../62-e132c-exit-e132d-plan.md) 顺序执行：先真实目录接收取消、部分缓存及资源结算；再审查目录专用恢复凭证及一次性签名授权；最后真实缺失范围请求和失败/过期/撤销竞争及 provider 槽。保持原身份、内容、角色、期限和一次性授权，不简单移除单文件保护或扩大现有许可。首项不新增生产恢复接口或协议。PR #73 已在真实 Provider 下验证多文件目录取消、部分缓存实际复验及显式 Core 缺失范围重新接收；全量候选 20/20 和独立日常 main 8/8 通过，见 [63](../63-e132d-directory-cancellation.md)。PR #74 实际认证目录跨进程控制服务关闭和发送方撤销、资源结算已通过全量候选 20/20、PAKE 4/4 和独立日常 main 8/8、PAKE 1/1，见 [64](../64-e132d-directory-control-interruption.md)。PR #75 真实重复认证拒绝和恢复禁用已通过全量候选 20/20、PAKE 4/4 和独立日常 main 8/8、PAKE 1/1，见 [65](../65-e132d-directory-authorization-boundary.md)。PR #76 目录恢复证据设计及测试专用原型已通过全量候选 20/20 与独立日常 main 8/8，见 [66](../66-e132d-directory-recovery-evidence-design.md)。PR #77 生产 Core 目录本地凭证及消费接口、真实空闲超时与严格结算后复验已通过全量候选 20/20、PAKE 4/4 与独立日常 main 8/8、PAKE 1/1，见 [67](../67-e132d-directory-core-recovery-evidence.md)。PR #78 目录专用签名用途域及固定编码测试原型和 listener 时序修复已通过全量候选 20/20、PAKE 4/4 与独立日常 main 8/8、PAKE 1/1，见 [68](../68-e132d-directory-resume-signature-design.md)。PR #79 原已批准目录交付的一次性签名授权测试组合已通过全量候选 20/20、PAKE 4/4 和独立日常 main 8/8、PAKE 1/1，见 [69](../69-e132d-directory-resume-authorization.md)。PR #80 目录恢复能力与兼容性契约测试原型已通过全量候选 20/20、PAKE 4/4 与独立日常 main 8/8、PAKE 1/1，见 [70](../70-e132d-directory-resume-capability.md)。PR #81 独立认证 bootstrap profile 与控制帧测试原型已通过全量候选 20/20、PAKE 4/4 与独立日常 main 8/8、PAKE 1/1，见 [71](../71-e132d-recovery-bootstrap-profile.md)。PR #82 原认证会话能力绑定与新签名用途测试原型已通过全量候选 20/20、PAKE 4/4 并合并，见 [72](../72-e132d-authenticated-capability-binding.md)。PR #83 已通过全量候选 20/20、PAKE 4/4 及独立日常 main 8/8、PAKE 1/1，见 [73](../73-e132d-live-control-lifecycle.md)。PR #84 已通过全量候选 20/20、PAKE 4/4 及独立日常 main 8/8、PAKE 1/1，见 [74](../74-e132d-registry-control-ownership.md)。PR #85 原 Worker、真实 provider 槽及控制结算测试原型已通过全量候选 20/20、PAKE 4/4 及独立日常 main 8/8、PAKE 1/1，见 [75](../75-e132d-worker-provider-slot.md)。PR #86 原 SMI4 单次签名许可及取消凭证拒绝测试原型已完成候选及独立 main 验收，见 [76](../76-e132d-live-signed-grant.md)；PR #87 root 测试专用真实超时 Core 证据消费及第二次 GET 已通过候选及独立 main 验收，见 [77](../77-e132d-honest-directory-recovery.md)；PR #88 合规接收端许可前及验签后但 Core 消费前撤销已通过候选及独立 main 验收，见 [78](../78-e132d-honest-receiver-revocation.md)；PR #89 真实超时接收端许可拒绝与篡改签名许可已通过候选及独立 main 验收，见 [79](../79-e132d-denied-invalid-directory-grant.md)；PR #90 实际第二次 GET 执行中撤销原控制及真实 Core 取消结算已通过候选及独立 main 验收，见 [80](../80-e132d-running-directory-revocation.md)。PR #91 第二次真实可重试空闲超时及一次性许可耗尽已通过候选及独立 main 验收，见 [81](../81-e132d-second-directory-timeout.md)。PR #92 实际目录恢复后原签名收据及最终 Registry 结算已通过候选及独立 main 验收，见 [82](../82-e132d-directory-receipt.md)。PR #93 错误签名收据拒绝及失败结算已通过候选及独立 main 验收，见 [83](../83-e132d-invalid-directory-receipt.md)。PR #94 有效收据验签与交付完成之间 Registry 撤销已通过候选 CI 并合并，独立 main 8/8、PAKE 1/1 通过，见 [84](../84-e132d-receipt-revocation.md)。PR #95 真实 CandidateWorker 普通目录接收后原收据成功结算与 Registry 撤销取消对照已通过候选及独立 main 验收，见 [85](../85-e132d-candidate-worker-receipt.md)。PR #96 真实 CandidateWorker 原控制连接关闭结算已通过候选与独立 main 验收，首次 macOS 间歇性失败及重跑见 [86](../86-e132d-worker-receipt-control-close.md)。PR #97 root 目录恢复测试夹具修正已完成候选及独立 main 验收，见 [87](../87-e132d-directory-recovery-fixture-stall.md)。PR #98 POSIX 真实 CandidateWorker 超时、原签名许可恢复与原收据结算已完成候选验收并合并，独立 main 验收通过，见 [88](../88-e132d-posix-candidate-worker-recovery.md)。PR #99 已验收恢复后无效收据取消结算；PR #100 已验收实际 BAO 导出范围；PR #101 已验收 Windows 原生恢复，PR #103/#104 已验收断点识别及只读请求观察器。PR #105 实际 CandidateWorker 两轮解码 GetRequest 序列及连接代次复验已通过全量候选 20/20、PAKE 4/4 和独立 main 8/8、PAKE 1/1（Windows GNU Nightly 原提交失败作业重跑通过）。该证据不等于原始网络帧字节验证或生产目录恢复。 见 [93](../93-e132d-candidate-wire-sequence.md)。PR #106 Windows 测试辅助进程失败路径回收、PR #107 结构化解码 GET 值与最终结算快照、PR #108 静态拒绝阶段诊断及 PR #109 局部诊断捕获与脱敏回归均已通过全量候选及独立 main 验收，分别见 [94](../94-e132d-windows-fixture-cleanup.md)、[95](../95-e132d-typed-wire-evidence.md)、[96](../96-e132d-recovery-diagnostics.md) 和 [97](../97-e132d-core-diagnostic-regression.md)。E13.2-D 第 2 项生产 profile 与帧格式评审及固定向量已完成本地验收，设计和结果见 [99](../99-e132d-production-bootstrap-profile.md)。Windows MSVC 根 workspace 全量测试为 579 passed、0 failed、12 ignored；独立 invitation workspace、PAKE 原型和 Python/Rust 固定向量均通过。本切片未核验远端 CI，也未运行跨平台生产接入验收。E13.2-D 第 3 项可信本地 profile 选择与 Registry 绑定已通过本地 Windows MSVC 验收，具体结果见 [100](../100-e132d-trusted-profile-registry.md)。DirectoryV1 仅在测试构建中存在；生产目录摘要、Ticket/Core 交付、Worker/provider 结算和恢复路径仍未开放，生产目录恢复仍禁用。下一项是第 4 项真实认证会话能力交换。
- [x] E13.2-D 第 3 项：可信本地 profile 选择与 Registry 绑定已通过 Windows MSVC 本地验收。根 workspace、独立 invitation workspace 三种配置和 PAKE 原型的测试、格式检查、`check`、严格 Clippy 均通过，详见 [100](../100-e132d-trusted-profile-registry.md)。Legacy 默认 schema 2 / `SMI3`；DirectoryV1 仅在测试构建中存在，并在 PAKE 后、摘要和 Ticket/Core 之前失败关闭，且不能使用旧恢复许可。目录邀请和生产目录恢复仍未开放；跨平台生产接入及远端 CI 未核验。
- [ ] E13.2-E：评估受保护邀请二维码及稳定适配器接入接口，明确定位与指纹来源，直接 bearer Ticket QR 保持独立。二维码不能自动授信。无确认不启动 Core。
- [ ] E13.2-F：真实多进程正负向、目录完整性与配额、签名/重放/篡改/拒绝/超时、取消和恢复，适用跨平台 CI、原 API/CLI 兼容、迁移说明和主线复验。

本阶段复用 TM1、现有 PAKE、资源、恢复和原子导出；如需调整协议必须在本文件及 02 冻结实际设计和兼容策略，保留已发布单文件流程。现有设计证据：[邀请确认](../01-invitation-confirmation-design.md)、[安全边界](../39-invitation-security-boundaries.md)、[严格结算](../45-invitation-checked-settlement.md)。v0.16.0 仅为规划建议，不承诺发布。

## Schema 4 能力交换准备证据

[固定向量测试](../../shared/invitation/adapter/proof/directory_resume/capability/production_v2.rs)验证双方显式选择、上下文和提议一致、拒绝无效记录及旧版签名。模块由 `#[cfg(test)]` 限定。复验只用本机合成数据，未启动真实对端，不验证网络交换或恢复传输。

### 2027-01-02：帧读写与恢复测试的证据范围

主线 `e1d82478dbe1689dcea61e4d867fca1f6f92cc00` 的[常规检查](https://github.com/bruceblink/sendmer/actions/runs/53194945665)八项、[隔离原型检查](https://github.com/bruceblink/sendmer/actions/runs/53194945887)一项均通过。两组证据不可拼接成一次真实会话：

- [帧读写测试](../../shared/invitation/adapter/bootstrap/production_profile.rs)使用内存字节。分片后仍有数据与提前结束不同，写入空间不足不能返回成功。在 macOS ARM64、Rust 1.101.0 的 `adapters/invitation` 执行 `cargo test --offline --locked --lib --features cli-candidate production_profile_smi5`，8 项通过。测试辅助函数不是生产解析器。
- [恢复测试](../../shared/invitation/adapter/bootstrap/recovery_profile/tests/capability_binding/live_control/registry_control/worker/consume.rs)使用合成数据与回环连接。此前 macOS 出现预期 8 次、实际 9 次 GET 的差异。[PR #113](https://github.com/bruceblink/sendmer/pull/113)仅将该测试的元数据请求尝试上限固定为 1，不改变产品重试策略，也不能由复跑推断额外请求的具体起因。

在仓库根目录执行 `cargo test --offline --locked --all-features --bin sendmer registry_directory_real_timeout_ -- --test-threads=1`，连续三轮各 9 项通过，分别用时 28.80、28.72、28.76 秒。这是串行复验，不证明其他并发负载下不再出现波动。

### 2027-01-02：回环与主线复验补充

[PR #115](https://github.com/bruceblink/sendmer/pull/115) 和 [PR #116](https://github.com/bruceblink/sendmer/pull/116) 将测试范围扩展到合成 TCP 回环。覆盖双方选择的四种组合，以及回复未读完就关闭写端的场景。仍是测试构建，不证明产品会话已经接入。

[PR #117](https://github.com/bruceblink/sendmer/pull/117) 区分了两个故障：

- [macOS 目录回读](https://github.com/bruceblink/sendmer/actions/runs/53216259074/job/164796281063)出现 11 条导出而非 10 条，多出一次元数据导出。两组需要精确计数的测试都将尝试上限设为 1；未改产品默认重试次数，也未放宽顺序断言。
- [Linux 独立丢包测试](https://github.com/bruceblink/sendmer/actions/runs/53219771361/job/164807388855)在 5% 随机丢包场景中断，未验证到有效载荷。这不是目录计数断言失败。仅补充受限诊断，未改变丢包参数。后续检查通过不能证明偶发中断的原因已消除。

主线 `c56bc46db56914acbf125803051fae8db9c4caf9` 的[常规检查](https://github.com/bruceblink/sendmer/actions/runs/53226250992)和[隔离原型检查](https://github.com/bruceblink/sendmer/actions/runs/53226250991)通过。

[PR #119](https://github.com/bruceblink/sendmer/pull/119) 的 9 项检查通过，合并提交为 `3a1315629585bf8396a95b59cf28ec82ce60c4d6`。[启动回归测试](../../adapters/invitation/tests/test_quic_assertions.py)只检查 Python 使用 `-O` 或 `-OO` 禁用断言时，脚本是否在参数解析前拒绝运行。该测试不传输数据，不能用来判定随机丢包问题已解决。

### 当前执行清单

E13.2-D 第 4 项尚未完成。按[第 99 号设计](../99-e132d-production-bootstrap-profile.md)执行。以下各项都需要真实会话证据，不重复用合成回环代替。

- [x] 记录双方实际使用的构建版本、平台和入口，先确认默认单文件路径行为不变。
  - 2027-01-02，提交 `e7ca8eacf80f2bb42d61b6658d0afea5875fca96`，macOS ARM64，Rust 1.101.0。发送和接收均使用同一 `sendmer-invitation-candidate` 0.1.0，SHA-256 为 `15092e13845a02e6b786a72eafafd928bf371ed7368a15e9d89c55d25d995563`。
  - 在 `adapters/invitation` 执行 `cargo build --locked --offline --features cli-candidate --bin sendmer-invitation-candidate`。使用 `tests/cli_pty.py` 中的 `exchange` 分别运行 `success` 和 `empty`，双方恢复参数保持默认关闭。两个独立伪终端分别执行 `send` 和 `receive`，仅使用本机回环直连（`--direct`）。
  - 44 字节与空文件两次均通过：双方退出码均为 0，输出逐字节相同，未创建恢复缓存。仅证明本机双进程的单文件路径，不代表目录协商、跨设备传输或 RoamSend 桌面联调通过。
- [ ] 双方都选择目录能力时，分别记录发送端和接收端的结果，核对两端是否一致。能力交换成功不等于目录传输完成。
- [ ] 分别核验只有发送端选择、只有接收端选择及回复中途结束三种情况。确认不会进入目录传输，记录失败阶段及资源回收结果。
- [ ] 将上述结果与对应提交和测试记录一起复核。任一场景缺少证据时保留未完成状态，不启用生产目录恢复，不进入下一阶段。
