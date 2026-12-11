# 06 E13.2 安全邀请能力扩展

[返回主线索引](../MAINLINE.md)

状态：新增规划阶段，尚未冻结新协议或实现。进入条件：05 验收，现有 E13.1 回归完整通过。已发布单文件安全邀请不重新开发；直接 Ticket 目录能力不等于目录邀请能力。

## 顺序与退出证据

- [x] E13.2-A：目录邀请的威胁模型、版本/协商兼容、摘要表示、文件和元数据边界、许可作用域与过期、无效输入处理。候选设计见 [53-e132-directory-invitation-threat-model.md](../53-e132-directory-invitation-threat-model.md)，审查记录见 [54-e132-directory-invitation-review.md](../54-e132-directory-invitation-review.md)。未审查前不改生产协议。
- [ ] E13.2-B：真实 TM1 根、文件数、总 payload 字节和清单身份与双方批准绑定。不能用宿主拼接任意 Ticket 替代已批准 Core 结果。设计有界元数据开销及精确配额。当前基线测试确认目录输入在 Core 准备前拒绝，固定单文件 <code>FileSummary</code> 协议保持不变。提交 48dfc61 的普通 CI 48789854757 和 PAKE CI 48789854923 均成功。摘要候选格式见 [55-e132-directory-summary-candidate.md](../55-e132-directory-summary-candidate.md)，提交 6b517cc 的摘要契约测试和完整 CI 48799752609 已成功。根侧摘要候选提交 eb865f4 的普通 CI 48843942226 已成功。Core 同源摘要切片已保存根类型、条目数、文件数、总 payload 字节、清单字节数和 SHA-256，并由 <code>DirectorySummary::from_handle</code> 绑定 Core collection 根 hash。目录摘要共享模型已固定为 99 字节，并通过版本、长度、数量关系和四项本地配额的负向测试。目录确认路径已验证发送方和接收方的同摘要视图、双方批准和一次性授权。Core 目录准备路径已通过真实目录、空子目录、文件数、总字节和清单身份测试。目录交付已通过真实跨进程发送、Ticket 根 hash 核对、TM1 接收和签名回执测试。提交后的普通 CI 48872167460 和 PAKE CI 48872167556 均成功。目录范围恢复和后续 E13.2-D 行为仍未完成。
- [ ] E13.2-C：真实目录传输组合；核对空目录、嵌套路径、可移植元数据、冲突/no-replace、无半导出、路径 traversal 和符号链接拒绝。当前已通过真实跨进程目录交付验证嵌套空子目录和空目录的 TM1 输出及签名回执。其余冲突、元数据和拒绝组合仍待补齐。
- [ ] E13.2-D：目录取消、部分缓存、授权范围内恢复、失败/过期/撤销竞争及 provider 槽；保持原身份、内容、角色、期限和一次性授权，不简单移除单文件保护或扩大现有许可。
- [ ] E13.2-E：评估受保护邀请二维码及稳定适配器接入接口，明确定位与指纹来源，直接 bearer Ticket QR 保持独立。二维码不能自动授信。无确认不启动 Core。
- [ ] E13.2-F：真实多进程正负向、目录完整性与配额、签名/重放/篡改/拒绝/超时、取消和恢复，适用跨平台 CI、原 API/CLI 兼容、迁移说明和主线复验。

本阶段复用 TM1、现有 PAKE、资源、恢复和原子导出；如需调整协议必须在本文件及 02 冻结实际设计和兼容策略，保留已发布单文件流程。现有设计证据：[邀请确认](../01-invitation-confirmation-design.md)、[安全边界](../39-invitation-security-boundaries.md)、[严格结算](../45-invitation-checked-settlement.md)。v0.16.0 仅为规划建议，不承诺发布。
