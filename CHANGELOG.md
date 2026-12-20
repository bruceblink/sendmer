# Changelog / 变更日志

本文件记录面向使用者的变更。研发主线、已验收切片及实际发布是不同状态。
正式版本以公开且非 Draft 的 [GitHub Releases](https://github.com/bruceblink/sendmer/releases) 和实际 registry 为准；
候选版本的变更在正式发布前不得宣称已经交付。历史发行详情保留原链接。
维护规则见 [Release 发布规范](docs/RELEASE.md)。

## Unreleased / 未发行

以下是相对于 v0.14.1 的研发记录，不承诺下一版本号、发布日期或功能已经可用。

### 研发与验证 / Development and validation

- R13.1-DualPath：完成隔离环境中的双路径切换及真实 relay、重启、缺失范围请求验证；物理网络验证不在证明范围。
- P13.1：独立内容导入及资源基准切片已验收。
- A13.1-A/B：公告契约及隔离 Linux IPv4 multicast 适配器已验收；没有正式发现入口。
- E13.2-A/B 完成目录邀请设计审查、TM1 目录摘要绑定、双端批准、目录交付及接收预检的研发验收；E13.2-C 目录接收与保存功能已完成研发验收，E13.2-D 目录传输取消与恢复进入首项验证。目录邀请未发行。
- E13.2-D：PR #110 共享 `Offer` 编码与认证上下文已合并到 `main`。该提交当时的 Windows MSVC 根 workspace 全量测试 567 项通过、0 项失败、12 项忽略；候选全量常规 CI 17/17、PAKE CI 4/4，以及合并后 `main` 日常常规 CI 8/8、PAKE CI 1/1 均通过。第 2 项生产 profile 与帧格式评审已另行完成本地验收，当前结果见 [99](docs/99-e132d-production-bootstrap-profile.md)。生产目录恢复仍禁用；PR #110 历史验收记录见 [98](docs/98-e132d-shared-bootstrap.md)。
- E13.2-D：已冻结目录专用 schema 4、`SMI5` 帧表、兼容边界、阶段顺序和 v2 签名编码，见 [99](docs/99-e132d-production-bootstrap-profile.md)。该项本地 Windows MSVC 验收通过：根 workspace 579 passed、0 failed、12 ignored；独立 invitation workspace 三种配置、PAKE 原型及 Python/Rust 固定向量均通过。未核验该项远端 CI；真实 Registry、Worker/provider 结算、Core 恢复和生产入口仍待后续实现。
- E13.2-D 第 3 项可信本地 profile 选择与 Registry 绑定已通过 Rust 1.100.1 Windows MSVC 本地验收。根 workspace 全功能测试 588 passed、0 failed、12 ignored；格式检查、全功能 `check` 和严格 Clippy 通过。独立 invitation workspace 默认配置为 137 passed；`core-transfer` 为 181 passed、4 ignored；`cli-candidate` 库为 181 passed、4 ignored，CLI 单元测试 7 passed，集成测试 3 passed。各配置的格式检查、`check` 和严格 Clippy 均通过。PAKE 原型 84 passed、2 ignored，格式检查、`check` 和严格 Clippy 通过。代码规模检查覆盖 258 个文件并通过。本切片未核验远端 CI 或跨平台生产接入。DirectoryV1 仅在测试构建中存在；目录邀请和生产目录恢复仍未开放。见 [100](docs/100-e132d-trusted-profile-registry.md)。
- 修复独立邀请工作区共享目录元数据测试缺少直接 `filetime` 开发依赖（[PR #63](https://github.com/bruceblink/sendmer/pull/63)）；候选与合并后主线常规 CI 均 20/20、PAKE 均 4/4。

- E13.2-C：PR #65 已完成真实认证目录邀请的根/嵌套符号链接拒绝及资源计数回归；候选和独立 main CI 均通过。
- E13.2-C：PR #66 将静态 TM1 无效来源检查前移至有界扫描，保留导入复验；候选与独立 main CI 均 20/20、PAKE 4/4，验收见 [58](docs/58-e132-tm1-source-preflight.md)。

- E13.2-C：PR #68 真实多层目录、空目录、零字节文件、同名文件、内容和可移植元数据核对；已有文件及目录冲突时保留原内容，并核对输出目录无多余条目。修订候选与独立 main 常规 CI 均 20/20、PAKE 4/4，见 [59](docs/59-e132-directory-receiving-saving.md)。

- E13.2-C：PR #69 真实 Provider 发送十类无效目录清单，接收端在元数据检查阶段拒绝，精确请求证据无完整载荷 GET，输出目录及外部哨兵不变；合法清单正向对照通过。候选与独立 main 常规 CI 均 20/20、PAKE 4/4，见 [60](docs/60-e132-invalid-directory-manifest.md)。

- E13.2-C：PR #70 真实接收首文件已保存到临时目录后制造后续目录创建冲突；失败后无不完整目标或临时目录，保留无关文件及完整恢复缓存，关闭原 Provider 后重新保存成功并清理缓存。候选与独立 main 常规 CI 均 20/20、PAKE 4/4，见 [61](docs/61-e132-directory-save-failure.md)。

- E13.2-C 阶段退出证据及 E13.2-D 目录传输取消与恢复的实施顺序见 [62](docs/62-e132c-exit-e132d-plan.md)；目录邀请仍未发行。

- E13.2-D：PR #73 真实多文件目录接收中途取消，保留首个完整载荷和第二个文件的实际已验证部分范围；唯一 Cancelled 终态，无半保存或自动第二次请求。重新取得缓存租约并复验实际 Blob Store；独立显式 Core 调用的实际数据 GET 等于缺失范围，完成保存和缓存清理。全量候选 20/20、独立日常 main 8/8 通过，见 [63](docs/63-e132d-directory-cancellation.md)。不等于目录邀请签名恢复。

- E13.2-D：PR #74 实际认证目录跨进程传输中途接收方关闭控制服务或发送方撤销；双方取消终态、资源计数归零，目标未提交，保留缓存条目及无关文件，原邀请终态不被恢复。全量候选 20/20、PAKE 4/4，独立日常 main 8/8、PAKE 1/1，见 [64](docs/64-e132d-directory-control-interruption.md)。

- E13.2-D：PR #75 真实已批准目录的第二次认证被拒绝，原 Worker 仍可交付原加密 Ticket；禁止的 ResumeRequest 被拒绝且不返回 ResumeGrant，失败交付后再次认证仍返回 Used，无接收缓存或目标提交，资源计数归零。全量候选 20/20、PAKE 4/4，独立日常 main 8/8、PAKE 1/1，见 [65](docs/65-e132d-directory-authorization-boundary.md)。

- E13.2-D：PR #76 目录本地恢复证据设计及测试专用缓存观察原型已通过全量候选 20/20 和独立日常 main 8/8，见 [66](docs/66-e132d-directory-recovery-evidence-design.md)。

- E13.2-D：PR #77 独立目录 Core 恢复凭证及显式消费接口，真实可重试传输空闲超时、严格资源结算、重新取得独占缓存租约、批准摘要及实际载荷/范围复验后才产生本地证据。真实第二次 Core 调用只请求实际缺失范围；取消、Ticket 变化和缓存完成变化不得产生或消费原证据。限制观察预算，不改变普通目录接收。全量候选 20/20、PAKE 4/4，独立日常 main 8/8、PAKE 1/1，邀请签名恢复仍禁用，见 [67](docs/67-e132d-directory-core-recovery-evidence.md)。

- E13.2-D：PR #78 目录恢复专用签名用途域、固定消息编码与兼容性测试原型及 listener 时序修复完成全量候选 20/20、PAKE 4/4 和独立日常 main 8/8、PAKE 1/1；八项专项覆盖固定向量、错误绑定、角色和旧用途域隔离。仅测试构建，不新增生产网络帧或授权状态，见 [68](docs/68-e132d-directory-resume-signature-design.md)。

- E13.2-D：PR #79 原已批准目录交付与 Registry 单次签名许可测试组合及接收方按值消费许可状态已完成全量候选 20/20、PAKE 4/4 和独立日常 main 8/8、PAKE 1/1；不新增生产恢复帧或实际 Core 恢复调用，见 [69](docs/69-e132d-directory-resume-authorization.md)。

- E13.2-D：PR #80 目录恢复能力契约及双方意愿固定签名记录、原会话/批准/Ticket 绑定与兼容性设计已通过全量候选 20/20、PAKE 4/4 与独立日常 main 8/8、PAKE 1/1；仅测试构建，无生产 profile 或帧变更，见 [70](docs/70-e132d-directory-resume-capability.md)。

- E13.2-D：PR #81 独立认证 bootstrap profile 与控制帧测试原型、实际 TCP PAKE 双向确认、旧协议双向拒绝与资源结算已通过全量候选 20/20、PAKE 4/4 与独立日常 main 8/8、PAKE 1/1，见 [71](docs/71-e132d-recovery-bootstrap-profile.md)。

- E13.2-D：PR #82 原认证会话与目录恢复能力绑定及新签名用途测试组合已通过全量候选 20/20、PAKE 4/4 并合并，见 [72](docs/72-e132d-authenticated-capability-binding.md)。

- E13.2-D：PR #83 已通过全量候选 20/20、PAKE 4/4 及独立日常 main 8/8、PAKE 1/1；真实认证 TCP 控制连接、原目录批准/Ticket/能力记录交换及实际 Wire/租约生命周期测试原型，见 [73](docs/73-e132d-live-control-lifecycle.md)。

- E13.2-D：PR #84 已通过全量候选 20/20、PAKE 4/4 及独立日常 main 8/8、PAKE 1/1；原 Registry publication、实际 PAKE permit/Session、双方批准、绝对期限及撤销绑定至原控制连接，见 [74](docs/74-e132d-registry-control-ownership.md)。

- E13.2-D：PR #85 测试专用原 Worker、真实 provider 槽与控制结算通过全量候选 20/20、PAKE 4/4 与独立日常 main 8/8、PAKE 1/1，见 [75](docs/75-e132d-worker-provider-slot.md)。
- E13.2-D：PR #86 原 SMI4 签名许可、原 Registry 原子消费、实际 Worker/provider 槽及取消凭证拒绝通过全量候选 20/20、PAKE 4/4 与独立日常 main 8/8、PAKE 1/1，见 [76](docs/76-e132d-live-signed-grant.md)。
- E13.2-D：PR #87 真实 iroh 空闲超时凭证、原会话签名许可、按值消费、独立实际缺失范围 GET 和缓存清理已通过候选 20/20、PAKE 4/4 与独立 main 8/8、PAKE 1/1，见 [77](docs/77-e132d-honest-directory-recovery.md)。
- E13.2-D PR #88 合规真实超时接收端许可前撤销、验签后但第二次 Core 前撤销已通过候选及独立 main 验收，见 [78](docs/78-e132d-honest-receiver-revocation.md)。
- E13.2-D PR #89 合规真实超时接收端许可被拒绝或收到篡改签名已通过候选及独立 main 验收，见 [79](docs/79-e132d-denied-invalid-directory-grant.md)。
- E13.2-D PR #90 第二次实际缺失范围 GET 执行中撤销原控制及真实取消结算已通过候选及独立 main 验收，见 [80](docs/80-e132d-running-directory-revocation.md)。
- E13.2-D PR #91：原控制保持存活时第二次实际可重试空闲超时，缓存保留、无第三次 GET 或许可及资源结算；全量候选 20/20、PAKE 4/4，独立日常 main 8/8、PAKE 1/1，见 [81](docs/81-e132d-second-directory-timeout.md)。
- E13.2-D PR #92：实际目录恢复后原用途 6 签名收据、原 Registry 完成及重复结算拒绝；全量候选 20/20、PAKE 4/4，独立 main 8/8、PAKE 1/1，见 [82](docs/82-e132d-directory-receipt.md)。
- E13.2-D PR #93：实际恢复后错误签名收据拒绝和失败结算；全量候选 20/20、PAKE 4/4，独立 main 8/8、PAKE 1/1，见 [83](docs/83-e132d-invalid-directory-receipt.md)。
- E13.2-D PR #94：实际恢复后有效原签名收据验签与交付完成之间 Registry 撤销；全量候选 20/20、PAKE 4/4，已 Rebase 合并，独立 main 8/8、PAKE 1/1 通过，见 [84](docs/84-e132d-receipt-revocation.md)。
- E13.2-D PR #95：真实 CandidateWorker 普通目录接收后原收据成功结算与 Registry 撤销取消对照，候选 20/20、PAKE 4/4，独立 main 8/8、PAKE 1/1，见 [85](docs/85-e132d-candidate-worker-receipt.md)。
- E13.2-D PR #96：真实 CandidateWorker 原收据验签后原控制连接关闭，拒绝成功结算并实际取消，候选 20/20（首次 macOS Stable 失败作业重跑通过）、PAKE 4/4，独立 main 8/8、PAKE 1/1，见 [86](docs/86-e132d-worker-receipt-control-close.md)。
- E13.2-D PR #97：root 实际目录恢复测试夹具按独立缺失范围绑定停顿并清理复用请求标识，候选 20/20、PAKE 4/4，独立 main 8/8、PAKE 1/1，见 [87](docs/87-e132d-directory-recovery-fixture-stall.md)。
- E13.2-D PR #98：POSIX 真实 CandidateWorker 目录超时、原签名 grant、缓存复验及收据结算已通过候选并合并，独立 main 验收通过，见 [88](docs/88-e132d-posix-candidate-worker-recovery.md)。
- E13.2-D：PR #99 实际恢复后无效原签名收据拒绝与 Worker 取消结算已通过候选及独立 main 门禁，见 [89](docs/89-e132d-candidate-worker-invalid-recovery-receipt.md)。PR #100 POSIX 实际 CandidateWorker 恢复后的 BAO 导出范围已通过候选 20/20、PAKE 4/4 和独立 main 8/8、PAKE 1/1，见 [90](docs/90-e132d-candidate-worker-resume-bao-ranges.md)。PR #101 Windows 原生 CandidateWorker 超时恢复正向和无效收据测试已通过候选 20/20、PAKE 4/4 及独立 main 8/8、PAKE 1/1，见 [91](docs/91-e132d-windows-candidate-worker-recovery.md)。PR #105 实际 CandidateWorker 两轮解码 GetRequest 序列及连接代次复验已通过全量候选 20/20、PAKE 4/4 和独立 main 8/8、PAKE 1/1（Windows GNU Nightly 原提交失败作业重跑通过）。该证据不等于原始网络帧字节验证或生产目录恢复。 见 [93](docs/93-e132d-candidate-wire-sequence.md)。原始 Wire 帧字节及生产目录恢复仍待完成。

- E13.2-D：PR #106 测试辅助进程失败路径回收、PR #107 结构化 GET 最终结算快照、PR #108 恢复凭证拒绝阶段及 PR #109 局部捕获与脱敏回归均通过全量候选及独立 main 验收。见 [94](docs/94-e132d-windows-fixture-cleanup.md)、[95](docs/95-e132d-typed-wire-evidence.md)、[96](docs/96-e132d-recovery-diagnostics.md)、[97](docs/97-e132d-core-diagnostic-regression.md)。

- 修复 Windows 原生交互测试工具对含连字符六词口令的截断；完整口令提取回归通过，生产口令生成、输入、认证和授权不变。见 [59](docs/59-e132-directory-receiving-saving.md)。

### 工程与文档 / Engineering and documentation

- 日常 CI 保留 8 个常规作业及 1 个适用的 PAKE 作业。全量 CI 包含 17 个常规作业和 4 个 PAKE 作业。Windows CI 统一使用 MSVC，导出取消专项在 Windows MSVC nightly 重复执行。见 [工程验收规则](docs/plan/03-quality-and-release.md)。

- 统一双语 README 功能 ToDo 与主线计划状态（已发布、已验收未发行、待完成）；保留阶段退出证据。
- 统一双语安装说明、开发计划、部署核验与 Release 门禁；正式 Tag 只能在最终准备提交通过 CI 后创建。
- 后续发行及演练使用四个目标。Windows 提供 x86_64 MSVC 资产。v0.14.1 已发布的 Windows GNU 资产仍可单独下载。见 [发布规范](docs/RELEASE.md)。

[研发主线和阶段证据](docs/MAINLINE.md) · [与 v0.14.1 的当前开发差异](https://github.com/bruceblink/sendmer/compare/v0.14.1...main)

## 0.14.1 — 2026-12-11（UTC+8）

- 正式维护发行；Tag 解引用提交 `568155b773e88fc3c9038b533dba1bd644b16677`。
- 包含直接 Ticket 文件/目录传输及可选交互式单普通文件邀请，支持可信指纹、双方明确批准、显式签名恢复与签名回执。
- 正式发布五个原生资产目标（Linux musl x86_64 / ARM64、macOS ARM64、Windows MSVC / GNU x86_64）；不提供 Intel macOS 预编译资产。
- [正式 GitHub Release](https://github.com/bruceblink/sendmer/releases/tag/v0.14.1) · [crates.io](https://crates.io/crates/sendmer/0.14.1) · [发行 CI](https://github.com/bruceblink/sendmer/actions/runs/48657518159)

## 历史版本 / Earlier releases

- [v0.13.0](https://github.com/bruceblink/sendmer/releases/tag/v0.13.0)
- [v0.12.0](https://github.com/bruceblink/sendmer/releases/tag/v0.12.0)
- [v0.11.2](https://github.com/bruceblink/sendmer/releases/tag/v0.11.2)
- [完整历史 Release](https://github.com/bruceblink/sendmer/releases)

v0.14.0 是历史失败发行，存在未发布 Draft；保留历史 Tag 和[候选说明](docs/RELEASE_NOTES_V0.14.0.md)，
不将它列为正式版本，不覆盖或补发。未在此重写早期版本的原始发行说明。
