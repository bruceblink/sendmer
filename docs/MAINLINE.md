# sendmer 主线开发计划

本文件是唯一现行计划入口。按序号读取 [docs/plan/](plan/) 中的专题文件。
专题文件定义各自范围、前置条件、实施顺序与验收条件；本索引维护当前执行位置。
历史候选和旧路线不再作为执行指令。最后一次路线对齐：2026-12-13。

## 0. 当前执行状态

- 正式版本、已验收主线及已完成能力：[01 项目基线与架构](plan/01-project-baseline.md)。
- **当前唯一开发任务：E13.2-C：目录接收与保存功能完善。** A13.1-B 已完成独立主线验收；E13.2-A/B 已完成设计审查及真实 TM1 摘要绑定、provider 预检验收。PR #63 候选及 Rebase 后 main 常规 CI 均 20/20、PAKE 均 4/4。现有跨进程目录、空目录、可移植元数据和目标冲突已有证据；PR #65 的来源符号链接及资源计数回归已通过独立 main CI（20/20、4/4）。PR #66 已完成发送前静态无效来源检查与导入复验的独立 main 验收（20/20、4/4）。PR #68 已完成真实多层目录接收、文件内容与元数据、完整目录树、目标冲突保护及口令提取修复的独立主线验收（20/20、4/4）；保留首次 Windows GNU 原生交互失败及根因边界，见 [59](59-e132-directory-receiving-saving.md)。PR #69 十类无效清单的真实 Provider 拒绝及 GET 边界已完成独立主线验收（20/20、4/4），见 [60](60-e132-invalid-directory-manifest.md)。当前切片验证首文件实际写入后的保存故障、失败清理和完整缓存重新保存，候选本地通过，见 [61](61-e132-directory-save-failure.md)。候选及独立 main 验收后，汇总 E13.2-C 退出证据，核对剩余边界。目录邀请仍未发行，不进入 E13.2-D。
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
