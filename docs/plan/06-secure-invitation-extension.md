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
- [ ] E13.2-D：目录传输取消与恢复功能完善。按 [62](../62-e132c-exit-e132d-plan.md) 顺序执行：先真实目录接收取消、部分缓存及资源结算；再审查目录专用恢复凭证及一次性签名授权；最后真实缺失范围请求和失败/过期/撤销竞争及 provider 槽。保持原身份、内容、角色、期限和一次性授权，不简单移除单文件保护或扩大现有许可。首项不新增生产恢复接口或协议。
- [ ] E13.2-E：评估受保护邀请二维码及稳定适配器接入接口，明确定位与指纹来源，直接 bearer Ticket QR 保持独立。二维码不能自动授信。无确认不启动 Core。
- [ ] E13.2-F：真实多进程正负向、目录完整性与配额、签名/重放/篡改/拒绝/超时、取消和恢复，适用跨平台 CI、原 API/CLI 兼容、迁移说明和主线复验。

本阶段复用 TM1、现有 PAKE、资源、恢复和原子导出；如需调整协议必须在本文件及 02 冻结实际设计和兼容策略，保留已发布单文件流程。现有设计证据：[邀请确认](../01-invitation-confirmation-design.md)、[安全边界](../39-invitation-security-boundaries.md)、[严格结算](../45-invitation-checked-settlement.md)。v0.16.0 仅为规划建议，不承诺发布。
