# sendmer 主线开发计划

本文件是唯一现行计划入口。按序号读取 [docs/plan/](plan/) 中的专题文件。
专题文件定义各自范围、前置条件、实施顺序与验收条件；本索引维护当前执行位置。
历史候选和旧路线不再作为执行指令。最后一次进度核对：2027-01-02。

## 0. 当前执行状态

- 正式版本、已验收主线及已完成能力：[01 项目基线与架构](plan/01-project-baseline.md)。
- **当前唯一开发任务：E13.2-D 目录传输取消与恢复，第 4 项真实认证会话能力交换。**
- 已有证据：第 3 项本地验收通过。第 4 项已覆盖固定数据、分段读写、合成回环与异常中断；[PR #119](https://github.com/bruceblink/sendmer/pull/119) 只修正测试脚本的启动条件。以上均不代表真实会话接入完成。
- 下一步按[第 4 项验收清单](plan/06-secure-invitation-extension.md#当前执行清单)核验实际会话。保留单文件默认路径，不开放生产目录传输和恢复，不提前进入 E13.2-E。

### 前序验收记录

- E13.2-A/B/C 已完成研发验收。PR #65/#66 发送前目录检查、PR #68 多层目录接收与已有目标保护、PR #69 无效清单拒绝、PR #70 保存故障清理与完整缓存重新保存，均通过候选及独立 main 验收。E13.2-C 退出证据见 [62](62-e132c-exit-e132d-plan.md)。PR #71 CI 分层优化已完成全量候选及日常 main 验收，PR #72 阶段文档已合并。PR #73 真实目录接收取消、实际部分缓存复验和显式 Core 缺失范围正向对照已通过全量候选 20/20 及独立日常 main 8/8，见 [63](63-e132d-directory-cancellation.md)。PR #74 实际认证目录接收方关闭控制服务、发送方撤销及双方资源结算已通过全量候选和独立日常 main 验收，见 [64](64-e132d-directory-control-interruption.md)。PR #75 真实重复认证拒绝与目录恢复禁用已通过全量候选和独立日常 main 验收，见 [65](65-e132d-directory-authorization-boundary.md)。PR #76 目录恢复证据设计及缓存观察原型已通过全量候选 20/20 和独立日常 main 8/8，见 [66](66-e132d-directory-recovery-evidence-design.md)。PR #77 独立 Core 目录恢复凭证的失败资格、严格结算及一次消费复验已完成全量候选 20/20、PAKE 4/4 及独立日常 main 8/8、PAKE 1/1，见 [67](67-e132d-directory-core-recovery-evidence.md)。PR #78 目录专用签名用途域、固定编码与兼容性测试原型及 listener 时序修复已通过全量候选 20/20、PAKE 4/4 和独立日常 main 8/8、PAKE 1/1，见 [68](68-e132d-directory-resume-signature-design.md)。PR #79 原已批准目录交付的单次签名授权测试组合已完成全量候选 20/20、PAKE 4/4 和独立日常 main 8/8、PAKE 1/1，见 [69](69-e132d-directory-resume-authorization.md)。PR #80 目录恢复能力与兼容性契约测试原型已通过全量候选 20/20、PAKE 4/4 与独立日常 main 8/8、PAKE 1/1，见 [70](70-e132d-directory-resume-capability.md)。PR #81 独立认证 bootstrap profile 与控制帧测试原型已通过全量候选 20/20、PAKE 4/4 与独立日常 main 8/8、PAKE 1/1，见 [71](71-e132d-recovery-bootstrap-profile.md)。PR #82 原认证会话与目录恢复能力绑定、新签名用途测试原型已通过全量候选 20/20、PAKE 4/4 并合并，见 [72](72-e132d-authenticated-capability-binding.md)。PR #83 已通过全量候选 20/20、PAKE 4/4 及独立日常 main 8/8、PAKE 1/1，见 [73](73-e132d-live-control-lifecycle.md)。PR #84 已通过全量候选 20/20、PAKE 4/4 及独立日常 main 8/8、PAKE 1/1，见 [74](74-e132d-registry-control-ownership.md)。PR #85 原 Worker、真实 provider 槽及控制结算测试原型已通过全量候选 20/20、PAKE 4/4 及独立日常 main 8/8、PAKE 1/1，见 [75](75-e132d-worker-provider-slot.md)。PR #86 原 SMI4 签名许可、真实槽等待及取消凭证拒绝测试原型已通过候选 20/20、PAKE 4/4 和独立 main 8/8、PAKE 1/1，见 [76](76-e132d-live-signed-grant.md)。PR #87 root 测试专用合规接收端真实超时凭证消费与独立实际缺失范围 GET 核查已通过候选 20/20、PAKE 4/4 及独立 main 8/8、PAKE 1/1，见 [77](77-e132d-honest-directory-recovery.md)。PR #88 合规接收端许可前与验签后但 Core 消费前撤销已通过候选 20/20、PAKE 4/4 及独立 main 8/8、PAKE 1/1，见 [78](78-e132d-honest-receiver-revocation.md)。PR #89 真实超时接收端许可拒绝与实际篡改签名许可已通过候选 20/20、PAKE 4/4 及独立 main 8/8、PAKE 1/1，见 [79](79-e132d-denied-invalid-directory-grant.md)。PR #90 第二次实际缺失范围 GET 执行中撤销原控制及真实 Core 取消结算已通过候选 20/20、PAKE 4/4 及独立 main 8/8、PAKE 1/1，见 [80](80-e132d-running-directory-revocation.md)。PR #91 原控制保持存活时第二次实际可重试空闲超时及一次性许可耗尽已通过候选 20/20、PAKE 4/4 及独立 main 8/8、PAKE 1/1，见 [81](81-e132d-second-directory-timeout.md)。PR #92 实际目录恢复后原签名收据及最终 Registry 结算已通过候选 20/20、PAKE 4/4 及独立 main 8/8、PAKE 1/1，见 [82](82-e132d-directory-receipt.md)。PR #93 实际恢复后错误签名收据拒绝及失败结算已通过候选 20/20、PAKE 4/4 及独立 main 8/8、PAKE 1/1，见 [83](83-e132d-invalid-directory-receipt.md)。PR #94 真实恢复后原有效收据验签与完成交付之间 Registry 撤销已通过候选 20/20、PAKE 4/4 并 Rebase 合并，独立 main 8/8、PAKE 1/1 通过，见 [84](84-e132d-receipt-revocation.md)。PR #95 真实 CandidateWorker 普通目录接收后原收据成功结算与 Registry 撤销取消对照已通过候选 20/20、PAKE 4/4 和独立 main 8/8、PAKE 1/1，见 [85](85-e132d-candidate-worker-receipt.md)。PR #96 真实 CandidateWorker 原收据验签后原控制连接关闭并实际取消结算，候选 20/20（macOS Stable 失败作业重跑通过）、PAKE 4/4，独立 main 8/8、PAKE 1/1，见 [86](86-e132d-worker-receipt-control-close.md)。PR #97 root 实际目录恢复测试夹具请求识别与停顿证据修正已通过候选 20/20、PAKE 4/4、独立 main 8/8、PAKE 1/1，见 [87](87-e132d-directory-recovery-fixture-stall.md)。PR #98 POSIX 真实 CandidateWorker 目录超时及原签名许可恢复测试已通过候选 20/20、PAKE 4/4 并合并，独立 main 验收通过，见 [88](88-e132d-posix-candidate-worker-recovery.md)。PR #99 实际恢复后无效原签名收据取消结算已通过候选及独立 main 门禁，见 [89](89-e132d-candidate-worker-invalid-recovery-receipt.md)。PR #100 POSIX 实际恢复 BAO 导出范围已通过全量候选 20/20、PAKE 4/4 与独立 main 8/8、PAKE 1/1，见 [90](90-e132d-candidate-worker-resume-bao-ranges.md)。PR #101 Windows 原生 CandidateWorker 真实超时恢复正负收据测试已通过候选 20/20、PAKE 4/4 和独立 main 8/8、PAKE 1/1，见 [91](91-e132d-windows-candidate-worker-recovery.md)。PR #103 已完成 Windows 测试辅助调试器断点识别收紧及验收状态同步。PR #104 测试专用 Wire GetRequest 观察接口已通过全量候选 20/20、PAKE 4/4 与独立 main 8/8、PAKE 1/1，见 [92](92-e132d-wire-get-observer.md)。PR #105 实际 CandidateWorker 两轮解码 GetRequest 序列及连接代次复验已通过全量候选 20/20、PAKE 4/4 和独立 main 8/8、PAKE 1/1（Windows GNU Nightly 原提交失败作业重跑通过）。该证据不等于原始网络帧字节验证或生产目录恢复。 见 [93](93-e132d-candidate-wire-sequence.md)。PR #106 Windows 测试辅助进程失败路径回收已通过全量候选 20/20、PAKE 4/4 及独立 main 8/8、PAKE 1/1，见 [94](94-e132d-windows-fixture-cleanup.md)。 PR #107 结构化解码 GET 值及最终结算快照已通过全量候选 20/20、PAKE 4/4 及独立 main 8/8、PAKE 1/1，见 [95](95-e132d-typed-wire-evidence.md)。PR #108 目录恢复凭证拒绝阶段诊断已通过全量候选 20/20、PAKE 4/4 及独立 main 8/8、PAKE 1/1，见 [96](96-e132d-recovery-diagnostics.md)。PR #109 Core 空闲超时测试环境的诊断捕获及脱敏回归已通过全量候选 20/20、PAKE 4/4 和独立 main 8/8、PAKE 1/1，见 [97](97-e132d-core-diagnostic-regression.md)。PR #110 共享 `Offer` 编码与认证上下文已合并到 `main` `cb272a03465915c01ec4fc8d31e669cdf4937501`。Windows MSVC 根 workspace 全量测试 567 项通过、0 项失败、12 项忽略；候选全量常规 CI 17/17、PAKE CI 4/4，合并后 `main` 日常常规 CI 8/8、PAKE CI 1/1 均通过，详细提交和运行记录见 [98](98-e132d-shared-bootstrap.md)。E13.2-D 第 2 项生产 profile 与帧格式评审已完成本地验收，详细设计和结果见 [99](99-e132d-production-bootstrap-profile.md)。Windows MSVC 根 workspace 全量测试为 579 passed、0 failed、12 ignored；独立 invitation workspace、PAKE 原型及 Python/Rust 固定向量均通过。本切片未核验远端 CI，也未完成跨平台生产接入验收。E13.2-D 第 3 项可信本地 profile 选择与 Registry 绑定已通过 Windows MSVC 本地验收，根 workspace 588 passed、0 failed、12 ignored；独立 invitation workspace 和 PAKE 原型本地验收通过，详见 [100](100-e132d-trusted-profile-registry.md)。DirectoryV1 仅在测试构建中存在；SMI5 目录摘要、Ticket/Core 交付和恢复路径仍未开放，目录邀请尚未发行。
- E13.2-D 第 3 项可信本地 profile 选择与 Registry 绑定已完成本地 Windows MSVC 验收。根 workspace 全功能测试 588 passed、0 failed、12 ignored，格式检查、`check` 和严格 Clippy 通过；独立 invitation workspace 默认、`core-transfer`、`cli-candidate` 三种配置及 PAKE 原型的本地测试、格式和静态检查均通过。详情见 [100](100-e132d-trusted-profile-registry.md)。Legacy 入口仍默认 schema 2 / `SMI3`；DirectoryV1 仅在测试构建中存在，并在 PAKE 后、目录摘要和 Ticket/Core 之前失败关闭，Registry 也拒绝其使用旧恢复许可。该次本地验收未覆盖远端 CI 或跨平台生产接入。
- 2027-01-02 复核第 4 项准备工作：主线 `6f267cf60939880ef7af1b6f81e1addede1d94c6` 的[常规检查](https://github.com/bruceblink/sendmer/actions/runs/52031241931) 8 项及[隔离原型检查](https://github.com/bruceblink/sendmer/actions/runs/52031241939) 1 项通过。上述检查不是目录邀请生产验收。另在 macOS ARM64、Rust 1.101.0 的 `adapters/invitation` 执行 `cargo test --offline --locked --lib --features cli-candidate typed_schema4_capability_api`，3 项通过，187 项未选。详见[第 4 项准备证据](plan/06-secure-invitation-extension.md#schema-4-能力交换准备证据)。
- S14.1、R13.1-DualPath 已验收；E13.1 单普通文件邀请已发布。保留回归门禁，不重新启动已完成的阶段。实体设备、物理网络及断电实验不阻塞一般研发，未执行不等于通过。

## 1. 计划文件与阅读顺序

| 序号 | 文件 | 职责 |
| --- | --- | --- |
| 01 | [01-project-baseline.md](plan/01-project-baseline.md) | 当前版本、产品边界、架构、已验收能力 |
| 02 | [02-core-contracts.md](plan/02-core-contracts.md) | 现有核心接口、安全、事件与恢复契约 |
| 03 | [03-quality-and-release.md](plan/03-quality-and-release.md) | 统一工程验收、合并与发布规则 |
| 04 | [04-performance-and-resources.md](plan/04-performance-and-resources.md) | 已验收：P13.1 性能与资源收尾 |
| 05 | [05-local-discovery.md](plan/05-local-discovery.md) | A13.1-A/B 已验收，后续发现能力待独立立项 |
| 06 | [06-secure-invitation-extension.md](plan/06-secure-invitation-extension.md) | E13.2 目录安全邀请 |
| 07 | [07-text-and-batch-input.md](plan/07-text-and-batch-input.md) | T13.1 文本、链接与批量输入 |
| 08 | [08-interoperability-and-mobile.md](plan/08-interoperability-and-mobile.md) | I13.1 接入、互通与移动端评估 |
| 09 | [09-web-and-connectivity.md](plan/09-web-and-connectivity.md) | W13.1 / O13.1 浏览器与连接生态候选 |
| 10 | [10-external-validation-and-risks.md](plan/10-external-validation-and-risks.md) | 非阻塞实验、风险与延期边界 |
| 90 | [90-history-index.md](plan/90-history-index.md) | 历史分卷、原始提交及证据追溯 |

研发主线：04 → 05 → 06 → 07 → 08 → 09（独立立项后）。01–03 为公共约束，10 为条件式实验，不是串行前置门禁。保留阶段 ID，文件编号仅定义阅读和执行顺序。

## 2. 维护规则

- 每次只推进一个可验收的主线切片。阶段结束后更新本索引的执行位置和相应专题退出证据。
- 不在历史文件、README 或 DEVELOPMENT 中维护另一份当前路线。README.md 和 README_ZH.md 的功能 ToDo 是本计划的双语摘要：区分已发行、已验收但未发行和未完成；只有验收证据成立才调整对应勾选状态。每次完成切片同步两份清单、CHANGELOG 和对应专题计划，不新增另一套阶段 ID。原 docs/01–49 的专题证据保持原路径；后续证据可继续按原有技术文档序号追加。
- 变更公共接口前先修订 02；变更验收或发布要求先修订 03。[Release 发布规范](RELEASE.md) 定义正式 Tag 前后门禁，[部署与安装手册](DEPLOYMENT.md) 定义交付核验，[变更日志](../CHANGELOG.md) 区分研发和发行。版本号是候选规划，不因测试、基准或文档变更自动发布。
- 文档拆分不改变生产协议、权限、默认值、API、依赖、版本或 CI 门禁。
- 原文完整归档见 [90 历史索引](plan/90-history-index.md)。历史中的“当前”“待验收”“下一步”按当时日期理解。

### 4.4 事件信封与结构化错误

旧链接兼容入口：[02 核心接口与安全契约 — 4.4 事件信封与结构化错误](plan/02-core-contracts.md#44-事件信封与结构化错误)。
