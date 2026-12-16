# E13.2-C 最终验收与 E13.2-D 目录传输取消与恢复开发计划

日期：2026-12-13。功能验收基线 main a9846f79f358274e67d0bd1eb7cacfdcfe76b648，
Tree e387893bbf3a1ee17e2a838d595b8648db95abf0。
[主线计划](MAINLINE.md) · [专题计划](plan/06-secure-invitation-extension.md) · [工程门禁](plan/03-quality-and-release.md)。

## 1. E13.2-C 退出证据

按 [设计审查](54-e132-directory-invitation-review.md) 和 06 专题计划的阶段退出范围，
以下切片均已合并并完成各自独立 main 复验：

- 来源检查及符号链接拒绝：[PR #65](https://github.com/bruceblink/sendmer/pull/65)、[57](57-e132-directory-source-rejection.md)；
  [PR #66](https://github.com/bruceblink/sendmer/pull/66)、[58](58-e132-tm1-source-preflight.md)。
- 多层目录、空目录、零字节及同名文件、可移植元数据、内容、已有文件及目录覆盖保护：
  [PR #68](https://github.com/bruceblink/sendmer/pull/68)、[59](59-e132-directory-receiving-saving.md)。
- 十类无效清单、实际元数据请求边界、合法清单对照：
  [PR #69](https://github.com/bruceblink/sendmer/pull/69)、[60](60-e132-invalid-directory-manifest.md)。
- 首个文件实际保存后目录创建失败、无不完整目标、临时目录清理、完整缓存重新保存：
  [PR #70](https://github.com/bruceblink/sendmer/pull/70)、[61](61-e132-directory-save-failure.md)。

PR #70 最终功能基线的常规 CI 20/20、PAKE 4/4 均首次通过，实际四个 stable 平台专项日志通过。
以上满足本阶段已经定义的研发验收范围，不等于目录邀请已经发行，也不扩大已发布的单文件 CLI。
仍保留未覆盖的磁盘耗尽、断电、关闭超时、所有平台路径别名/ACL 及并发文件系统竞争边界。
真实多设备、物理网络、跨平台完整目录邀请和后续授权竞争仍按相应阶段验收，不冒称通过。

## 2. E13.2-D 当前实现边界

审查基线中的实际源码：
- shared/invitation/adapter/control/prepare/directory.rs：目录准备使用原 worker、真实摘要、单接收方限制；目录 reservation 已有 cancel，但不能据此宣称实际传输中途取消已验收。
- shared/invitation/adapter/control/prepare/delivery.rs：目录接收调用 receive_expected_directory，monitor 观察原控制连接，取消后等待 Core 结束；目录发送的 read_delivery_reply(false) 保持恢复请求禁用。
- src/core/receiver/resume/enabled.rs：eligible_failure 只允许已批准单文件、无活动临时导出、Transferring 阶段可重试 Timeout；ReceiveRecoveryEvidence 持有单文件期望、Ticket 摘要和实际缺失范围证明，重新打开缓存时复验，不代表网络许可。
- [保存失败证据](61-e132-directory-save-failure.md)：完整缓存可离线重新保存，不是部分缓存、签名恢复或第二次邀请授权证据。

## 3. 实施顺序及验收范围

首项只验证真实目录接收取消，不新增协议、生产恢复接口或放宽单文件限制。
先用合法 TM1、多文件目录、可控本地 Provider 的实际限速或阻塞和真实传输进度触发取消；
要求确实产生部分文件载荷范围、唯一 Cancelled 终态、不提交目标、不残留本次临时目录、
保留符合现有规则的有效缓存；在释放接收资源后重新取得缓存租约，核对真实 Blob Store
的已验证范围，而非仅凭事件或 recovery.json 判断。保留正向对照。之后验证实际认证目录的
控制连接中断、发送端撤销和拒绝重复授权，确认 worker、provider、连接和 KDF 资源结算。
首项 Core 取消和部分缓存测试已通过 PR #73 全量候选及独立 main 验收，见 [63](63-e132d-directory-cancellation.md)；实际认证目录控制服务关闭与发送方撤销已通过 PR #74 全量候选和独立 main 验收，见 [64](64-e132d-directory-control-interruption.md)。重复认证拒绝及当前恢复禁用已通过 PR #75 全量候选和独立 main 验收，见 [65](65-e132d-directory-authorization-boundary.md)。目录恢复证据设计及测试专用原型已通过 PR #76 候选与独立 main 验收，见 [66](66-e132d-directory-recovery-evidence-design.md)。PR #77 独立 Core 目录本地凭证已完成候选和独立 main 验收，见 [67](67-e132d-directory-core-recovery-evidence.md)；PR #78 目录专用签名编码测试原型已完成候选及独立 main 验收，见 [68](68-e132d-directory-resume-signature-design.md)；PR #79 原会话一次性授权测试组合已完成候选及独立 main 验收，见 [69](69-e132d-directory-resume-authorization.md)。PR #80 能力与兼容性契约测试原型已通过候选及独立 main 验收，见 [70](70-e132d-directory-resume-capability.md)。PR #81 独立认证 bootstrap profile 与控制帧测试原型已通过候选及独立 main 验收，见 [71](71-e132d-recovery-bootstrap-profile.md)。PR #82 原认证会话能力绑定与新签名用途测试原型已通过全量候选 CI 并合并，见 [72](72-e132d-authenticated-capability-binding.md)。PR #83 已通过全量候选 20/20、PAKE 4/4 及独立日常 main 8/8、PAKE 1/1，见 [73](73-e132d-live-control-lifecycle.md)。PR #84 已通过全量候选 20/20、PAKE 4/4 及独立日常 main 8/8、PAKE 1/1，见 [74](74-e132d-registry-control-ownership.md)。PR #85 原 Worker、真实 provider 槽及控制结算测试原型已通过全量候选 20/20、PAKE 4/4 及独立日常 main 8/8、PAKE 1/1，见 [75](75-e132d-worker-provider-slot.md)。PR #86 原 SMI4 单次签名许可与取消凭证拒绝测试原型已通过候选及独立 main 验收，见 [76](76-e132d-live-signed-grant.md)。PR #87 root 测试专用真实超时凭证消费与实际缺失范围 GET 已通过候选及独立 main 验收，见 [77](77-e132d-honest-directory-recovery.md)。PR #88 root 测试专用真实超时接收端许可前及验签后但 Core 消费前撤销已通过候选及独立 main 验收，见 [78](78-e132d-honest-receiver-revocation.md)。PR #89 真实超时接收端许可拒绝与篡改签名许可已通过候选及独立 main 验收，见 [79](79-e132d-denied-invalid-directory-grant.md)。PR #90 实际第二次 GET 执行中撤销原控制及真实 Core 取消结算已通过候选及独立 main 验收，见 [80](80-e132d-running-directory-revocation.md)。PR #91 第二次实际可重试空闲超时及一次性许可耗尽已通过候选及独立 main 验收，见 [81](81-e132d-second-directory-timeout.md)。PR #92 实际恢复后原签名收据及最终 Registry 结算已通过候选及独立 main 验收，见 [82](82-e132d-directory-receipt.md)。PR #93 错误签名收据拒绝及失败结算已通过候选及独立 main 验收，见 [83](83-e132d-invalid-directory-receipt.md)。PR #94 有效收据验签后、交付完成前 Registry 撤销已通过候选 CI 并合并，独立 main 8/8、PAKE 1/1 通过，见 [84](84-e132d-receipt-revocation.md)。PR #95 真实 CandidateWorker 普通目录接收后原收据成功结算与 Registry 撤销取消对照已通过候选及独立 main 验收，见 [85](85-e132d-candidate-worker-receipt.md)。PR #96 真实 CandidateWorker 原控制连接关闭结算已通过候选及独立 main 验收，首次 macOS 间歇性失败及重跑见 [86](86-e132d-worker-receipt-control-close.md)。当前 root 目录恢复测试夹具修正候选见 [87](87-e132d-directory-recovery-fixture-stall.md)，仍待验收，生产邀请网络恢复仍禁用。

在取消边界验收后，才审查目录专用的本地恢复凭证设计。任何新生产接口须先更新
[核心合同](plan/02-core-contracts.md)，并核对 [威胁模型](53-e132-directory-invitation-threat-model.md)。
恢复范围绑定同一真实目录摘要（根类型、条目数、文件数、总字节、清单长度及摘要、载荷根）、
原 Ticket、邀请与尝试 ID、双方临时身份、授权签名、绝对期限和本地输出/缓存路径。
仅对实际结算成功、符合既定可重试条件且重新打开后证明有有效部分缓存的失败考虑恢复。
用户取消、过期、撤销、无有效范围、完整缓存、永久错误、路径或摘要变化、旧连接未释放
不得产生新的网络恢复许可。恢复证据不等于授权；必须再验证同一原会话的一次性签名许可。
不允许复用单文件证据的类型假设或直接删除 eligible_failure 的单文件保护。

后续使用真实 Provider 观察第二次请求的缺失范围，验证签名篡改、重放、其他目录/会话、
过期、拒绝、撤销和旧 provider 槽竞争；保持一次性授权与相同期限。任何协议变化必须先审查
用途域、版本及旧客户端拒绝行为，不隐式降级。未经本阶段独立验收不进入 E13.2-E。

## 4. 工程执行

[PR #71](https://github.com/bruceblink/sendmer/pull/71) 全量候选 [20/20](https://github.com/bruceblink/sendmer/actions/runs/49101233526)、[4/4](https://github.com/bruceblink/sendmer/actions/runs/49101233528) 已通过，Rebase 合并为 29b0a50b1e53780c62577746dd5c5f2186289994。准确 main 日常 [常规 CI 8/8](https://github.com/bruceblink/sendmer/actions/runs/49102415146)、[PAKE 1/1](https://github.com/bruceblink/sendmer/actions/runs/49102415145)、[只读配置预检](https://github.com/bruceblink/sendmer/actions/runs/49102415156) 均通过。实际三平台日志确认原生交互和缺失范围全量 CLI 回归执行；独立重复专项与 Release smoke 不再执行。macOS 作业步骤摘要将交互 smoke 标为 skipped，但实际日志 151043339615 显示该命令及通过记录；以实际日志为证据。24→9 为两项日常工作流作业数，另有本次发布配置改动触发的独立预检，不等于耗时或计费降幅。
阶段文档合并前已核对 PR #71 准确 main 和实际日常验收结果；继续保持单一主线切片。
纯文档合并不重跑代码矩阵；新增 D 的安全、取消和恢复切片采用适用全量/专项门禁，
按实际 GitHub 作业、日志、审查、Rebase 和独立 main 结果收敛，不降低安全验收。
不创建 Tag 或 Release，正式版本保持 v0.14.1。
