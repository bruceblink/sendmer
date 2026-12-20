# E13.2-D：可信本地 profile 选择与 Registry 绑定

[返回主线索引](MAINLINE.md)

## 术语

- **协议 profile（protocol profile）**：本地选定的一组邀请编码和帧规则。对端提供的网络字段不能选择或更改本地 profile。
- **Registry**：保存邀请发布、认证会话、期限和一次性状态的进程内记录。本项只把 profile 绑定到这些记录，不新增网络授权。
- **生产目录路径**：允许目录摘要、Ticket 和 Core 传输进入真实 SMI5 会话的路径。本项没有开放该路径。

## 当前状态

本项已完成本地 Windows MSVC 验收。Rust stable 为 1.100.1，host 为 `x86_64-pc-windows-msvc`。根 workspace 格式检查、全功能 `check`、严格 Clippy 和全量测试均通过；全量测试为 588 passed、0 failed、12 ignored。代码规模检查通过，覆盖 258 个文件，限制为 600 行/文件和 120 行/函数。

独立 invitation workspace 默认配置为 137 passed、0 failed、0 ignored；`core-transfer` 为 181 passed、0 failed、4 ignored；`cli-candidate` 库为 181 passed、0 failed、4 ignored，CLI 单元测试 7 passed，集成测试 3 passed。三种配置的格式检查、`check` 和严格 Clippy 均通过。独立 PAKE 原型为 84 passed、0 failed、2 ignored，格式检查、`check` 和严格 Clippy 均通过。

本切片没有核验远端 CI，也没有运行跨平台生产接入验收。目录邀请仍未发行。公开 Legacy 入口和 CLI 继续使用 schema 2 / `SMI3`。`DirectoryV1` 仅在测试构建中存在；生产构建没有可调用的 profile 选择器，也没有 SMI5 目录交付或恢复路径。

## 实现范围

1. `BootstrapProfile` 的生产构建只包含 `Legacy`；测试构建另外包含仅用于验收的 `DirectoryV1` 和 `RecoveryV1`。现有 `ControlOwner::listen`、`connect` 与 Admission 默认入口选择 `Legacy`。内部 profile 入口接收调用方传入的本地值；Offer 内容不能覆盖它。
2. `Offer` 编码、解析、pin 校验和 `Context` 生成沿用所选 profile。接收端按本地选择的 schema 解析 Offer 和 Hello；不自动协商，也不在解析失败后换用 Legacy。
3. Admission 将 profile 写入 Registry publication。Registry Entry、Publication 和 Session 保存相同 profile，并与 generation 一起核对。会话状态不能借其他 publication 或 generation 改变 profile。
4. 控制 Wire 根据 profile 使用对应 magic 和帧头。Legacy 路径继续使用原 `SMI3` 编码。DirectoryV1 使用 `SMI5` 编码 Offer、Hello 和认证阶段帧。
5. DirectoryV1 的 SMI5 认证流程在 PAKE 确认后，以既有 `State` 错误失败关闭。该检查发生在控制对象返回前，因此目录摘要确认、Ticket envelope 读取或发送、Core 传输和收据都不能从当前入口开始。
6. DirectoryV1 不接受 Legacy 单文件 Summary、旧 Receipt 或 ResumeRequest/ResumeGrant。Registry 的旧 `grant_resume` 入口也拒绝 DirectoryV1 session。旧 Legacy profile 的现有恢复行为保持有效。

源码位置：[BootstrapProfile 与生命周期类型](../shared/invitation/lifecycle/mod.rs)、[Registry profile 绑定](../shared/invitation/lifecycle/registry/mod.rs)、[Offer 与 pin 解析](../shared/invitation/adapter/bootstrap.rs)、[Admission 发布入口](../shared/invitation/adapter/admission.rs)、[ControlOwner 入口](../shared/invitation/adapter/control.rs)、[profile 帧规则与交付拒绝](../shared/invitation/adapter/control/wire.rs)。

## 源码中加入的测试范围

工作树增加了本地 profile 与 Offer/Admission/Registry 绑定测试、Legacy 默认行为回归，以及 DirectoryV1 与 Legacy magic/Offer/Hello 不匹配时的拒绝测试。测试还检查 DirectoryV1 在认证后、返回控制对象前失败，Registry 不允许 DirectoryV1 使用旧恢复许可。

本地测试通过了 profile 与 Offer/Admission/Registry 绑定、Legacy 默认行为、真实 SMI5 schema 错配拒绝、Legacy magic 错配拒绝、过期 Offer 在 KSF 前拒绝且不重试、撤销中断 PAKE 并释放连接和 KSF 资源，以及 DirectoryV1 不能使用旧恢复许可。这些结果只证明当前 profile 选择与拒绝边界，不证明生产 SMI5 目录交付或恢复可用。

## 验收边界

本地验收确认：

- Legacy 公共入口、CLI、Offer/Context 编码和旧恢复许可行为保持兼容。
- profile 只来自可信内部调用；错误 magic、schema、帧型和跨 profile 会话均失败关闭，不重新协商或降级。
- Registry publication、Entry、Session 和 Control/Wire 绑定同一个 profile；Registry 会按 profile 与 generation 核验会话。
- DirectoryV1 在 PAKE 后、摘要、Ticket 和 Core 之前失败；不能调用 Legacy grant、发送 Legacy ResumeGrant 或进入 Core。专项测试验证过期 Offer 在 KSF 前拒绝，撤销中断进行中的 PAKE，并释放连接和 KSF 资源。
- 根 workspace、独立 invitation workspace 和 PAKE 原型的本地 MSVC 检查均通过，精确统计见“当前状态”。

本项尚无跨平台生产接入证据，也未核验远端 CI。SMI5 capability exchange、目录 Ticket 交付、真实 Worker/provider/Core 结算、目录恢复和生产互通仍属于后续工作。目录恢复保持禁用。

## 下一步

下一项是第 4 项：在真实认证会话中实现能力交换。实现和验证必须按 [99 号设计](99-e132d-production-bootstrap-profile.md)执行，并在进入 Ticket/Core 路径前完成所需验证。本项没有开放生产目录路径。
