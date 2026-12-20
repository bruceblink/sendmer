# E13.2-D：共享启动协商设计与后续接入计划

## 术语

- **启动协商（bootstrap）**：读取邀请、固定协议 profile，并建立认证尝试。它不负责本地信任判断、用户批准或目录恢复授权。
- `Offer`：固定编码的邀请数据，包含邀请 ID、到期时间、发送方公钥、控制端口和协议 profile。
- **协议配置（profile）**：五字节的版本、密码套件和短口令模式字段。它用于解释 `Offer` 编码，不代表用户授权。
- `Context`：PAKE 使用的认证上下文。它包含尝试 ID、双方身份和完整 `Offer` 编码的 SHA-256 摘要。
- **完整指纹（pin）**：通过独立可信渠道取得的邀请身份指纹。当前 v1 指纹绑定邀请 ID 和发送方公钥，不选择协议 profile。
- `Wire`：按预期帧种类和固定长度读写控制连接的实现。`SMI3` 与测试候选 `SMI4` 使用不同帧头。

## 记录状态

本文记录第一项设计、已实现代码和当前验收状态。审查基线为
`72190645c2f949d42ee39f793710c359bebe108f`。第一项代码已完成验收。
本地验收使用 Windows Rust stable 1.100.1，host 为 `x86_64-pc-windows-msvc`。
PR #110 已合并到 `main` 提交 `cb272a03465915c01ec4fc8d31e669cdf4937501`。本机、候选 CI 和合并后 `main` 的完整验收结果见第 3 节。
生产 profile 与 SMI5 帧编码设计及固定向量已完成本地验收，详见 [99](99-e132d-production-bootstrap-profile.md)。该项没有验证真实 Registry、Worker、Provider 结算或 Core 恢复；本切片也未核验远端 CI。生产目录恢复路径仍禁用。

## 1. 基线与主要风险

- [70](70-e132d-directory-resume-capability.md) 要求接收方从可信本地输入选择预期 profile 和完整 pin。未知、缺失或错误 profile 必须失败关闭，不自动降级。
- [71](71-e132d-recovery-bootstrap-profile.md) 使用 schema 3 和 `SMI4` 做测试原型。候选复用原 `Offer` 固定字段，但不分配生产版本，也不开放生产监听器。
- [72](72-e132d-authenticated-capability-binding.md) 保留实际 PAKE 确认状态，并把 profile 放进测试签名输入。后续批准、Ticket 和能力记录仍有独立的会话绑定要求。
- [97](97-e132d-core-diagnostic-regression.md) 完成诊断回归验收，但没有确认历史存储异常根因。生产目录网络恢复仍禁用。
- 基线源码中的 `Offer` 没有保存 profile。测试候选另用 `RecoveryOffer` 替换 schema 字节，再分别计算摘要、建立 `Context`、生成接收尝试并核对发送方 hello。这会重复实现同一组身份绑定规则。

主要风险是编码 profile 与认证上下文不一致。若解析器先把 schema 3 改写成 schema 2 再生成 `Context`，接收端可能认证被归一化的字节，而发送端按实际 Offer 摘要核对 hello。另一风险是把身份 pin 当成版本选择。当前 pin 不绑定 profile，所以必须从可信本地输入选择预期 profile；不得由网络 Offer 自动选择或降级。

## 2. 后续适配器工作拆分

各项按顺序实施。每项单独定义代码范围和验收结果。前一项未验收时，不把后一项写成已完成。

1. **共享 `Offer` 编码与认证上下文（第一项，验收完成）**：把 profile 存入 `Offer` 的私有字段。生产 Legacy 和测试 RecoveryV1 共用固定字段编解码、精确 Offer 摘要、`Context` 生成、接收尝试与 pin 校验、发送方 hello 核对。只在测试构建提供 RecoveryV1；公开 Legacy 方法和 schema 2 行为不变。保留原断言和实际 PAKE 测试。详细设计和当前验收见第 3 节。
2. **生产 profile 与帧格式评审（设计冻结，本地验收完成）**：[99](99-e132d-production-bootstrap-profile.md) 确定 schema 4、`SMI5`、Kind/长度表、严格阶段顺序、兼容拒绝和 v2 签名输入。候选 schema 3 与 `SMI4` 仍不是生产分配。本项通过独立向量、test-only 帧模型、邀请 workspace、PAKE 原型和根 workspace 本地验收；未验证真实 Registry、Worker/provider 结算或 Core 恢复，也未核验本切片远端 CI。
3. **可信本地选择与 Registry 绑定（下一项）**：把本地选定的 profile 通过受控内部入口传入邀请发布、接收和 Registry publication/session 状态。网络字段不能改变本地选择；现有公开 Legacy 入口和实际 CLI 继续默认 schema 2/SMI3。该项暂不开放用户选择、目录恢复权限或 Core 恢复；SMI5 必须在未接入后续能力交换前拒绝交付和恢复授权。验收覆盖真实 Admission/Registry/ControlOwner 路径、错误选择拒绝、撤销与到期后的拒绝，以及不发生重新协商。
4. **真实认证会话中的能力交换**：在既有控制连接和真实 PAKE 确认后，按值保存双方能力声明与回复。签名输入绑定原 `Context`、实际 offer 摘要、双方身份、目录批准和已验证 Ticket。验收覆盖双方拒绝、记录替换、重放、跨尝试和旧单文件签名用途隔离；不改变旧单文件恢复编码。
5. **恢复许可与 Core 资源结算接入**：把已验收的目录 Core 失败证据、实际缺失范围、Registry 单次许可、原 Worker、provider 槽、严格资源结算和签名收据接入同一真实会话。验收覆盖成功、失败、取消、撤销、到期、第二次超时、无效收据和资源结算。能力声明本身不得生成恢复凭证或许可。
6. **生产互通与退出验收**：只有前五项独立通过后，才评审是否开放生产目录恢复。验收覆盖旧端与新端组合、未知版本拒绝、真实控制帧截断或乱序、期限与撤销竞争和跨平台回归。第 5 节记录原始 GET 编码字节的历史验收范围和现有证据边界。

## 3. 第一项实现与验收

### 范围与前置条件

- `Offer` 新增内部 profile 值。Legacy 构造器继续固定使用 schema 2、P-256 suite 1 和 short-code mode 1。
- 固定字段编码器按 `Offer` 保存的 profile 写入原五字节位置。解析器接收本地预期 profile，只接受完全匹配的固定长度编码。
- 生产 `Offer::parse`、`PinnedOffer::parse` 和 `PublishedOffer::new` 保持 Legacy 语义。不得增加会让生产调用方选择 schema 3 的公开入口。
- RecoveryV1 的 profile 常量、创建入口和解析入口只在 `cfg(test)` 下存在。测试 schema 3 仍不是生产协议编号。
- 本项只统一邀请编码与认证绑定，不进入 E13.2-E，不创建 Tag 或 Release，也不开放网络路径。
- 测试候选的 `RecoveryOffer` 只保留测试帧驱动职责。它委托共享 `Offer` 完成字段解析、pin 核对、到期检查、摘要和 `Context` 生成，不再复制这些规则。
- `Offer::digest` 对实际编码后的完整 Offer 求 SHA-256。不得用 schema 2 归一化副本生成候选摘要。
- `ReceiverAttempt` 从同一 `Offer` 生成原 `Context` 和 hello。发送方从保存的同一 `Offer` 核对 hello 摘要，并创建相同 `Context`。profile 通过完整 Offer 摘要进入 PAKE 绑定；不新增可选帧。
- 只共用 Offer 固定字段编解码及认证绑定。生产 `SMI3` 与测试 `SMI4` 的外层帧头、Kind 和读取顺序保持分开；本项不扩大任一解析器接受的帧集合。

### 验收条件

- Legacy 固定向量、编码长度、完整指纹、Offer 摘要、旧解析行为和 hello 断言保持原值。
- 公共 Legacy 方法签名不变；普通发布仍产生 schema 2。生产解析器和生产构建拒绝 schema 3。
- 测试 RecoveryV1 编码仍为原 Offer 长度，五字节 profile 精确为候选值。未知 schema、错误长度、错误 pin、过期、字段篡改和弱公钥都被拒绝。
- 同一身份的 Legacy 与 RecoveryV1 保持相同 v1 pin，但完整 Offer 摘要不同。显式预期 profile 决定解析结果；错误 profile 不得回退。
- 保留既有断言覆盖的安全条件。候选摘要断言以实际完整编码为准，并继续证明它与 Legacy 摘要不同；不得删除 Legacy 固定向量、候选拒绝、pin、到期和上下文替换检查。
- 接收尝试的 `Context` 和 hello 使用 RecoveryV1 实际编码摘要。发送方对同一 hello 得到相同 `Context`；替换 profile、端口或摘要后必须拒绝。
- 保留原 schema 2 PAKE、schema 3 loopback TCP PAKE、双向 MAC、Ready 与上下文替换拒绝断言。不得用合成密码学结果替代实际 PAKE。
- 旧单文件邀请、目录恢复禁用状态、已验收的恢复测试和公开 CLI 行为不变。

### 验证命令

以下命令用于第一项代码切片。当前已执行结果见“当前验收结果”。

在 `adapters/invitation` 独立 workspace：

```sh
cargo fmt --all -- --check
cargo test --locked --all-targets
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --features core-transfer --all-targets
cargo clippy --locked --features core-transfer --all-targets -- -D warnings
```

在 `tests/pake-prototype` 独立 workspace：

```sh
cargo fmt --all -- --check
cargo test --locked --test exchange -- --nocapture
cargo clippy --locked --all-targets -- -D warnings
```

在仓库根目录，按 [03 工程验收计划](plan/03-quality-and-release.md) 执行：

```sh
cargo fmt --all -- --check
cargo check --locked --workspace --all-features --bins --tests --examples
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-features --bins --tests --examples
```

候选按工程计划运行 17 个全量常规 CI 作业和 4 个 PAKE 作业。合并后，在对应的 `main` 提交上独立运行 8 个日常常规作业和 1 个 PAKE 作业。Windows 作业使用 MSVC。

### 当前验收结果

- 独立邀请 workspace 默认功能：117 项测试通过，严格 Clippy 通过。
- 独立邀请 workspace `core-transfer`：161 项测试通过，4 项按设计忽略，严格 Clippy 通过。
- 独立邀请 workspace `cli-candidate`：7 项单元测试和 3 项集成测试通过，严格 Clippy 通过。
- 独立 PAKE 原型：83 项测试通过，2 项按设计忽略，严格 Clippy 通过。
- 根 workspace 格式检查、全功能 `cargo check`、全功能严格 Clippy 和无默认功能严格 Clippy 已通过。bootstrap 专项为根包 64 项通过、6 项按设计忽略，独立邀请包 26 项通过。
- Windows MSVC 根 workspace 全量测试：567 项通过、0 项失败、12 项忽略。
- 候选提交 `a020d6d6c6e2169337ef8ba9a644b7892515285f`：全量常规 CI 17/17、PAKE CI 4/4 通过，分别见[常规运行](https://github.com/bruceblink/sendmer/actions/runs/50580427243)和 [PAKE 运行](https://github.com/bruceblink/sendmer/actions/runs/50580427254)。
- 合并提交 `cb272a03465915c01ec4fc8d31e669cdf4937501`：日常常规 CI 8/8、PAKE CI 1/1 通过，见[常规运行](https://github.com/bruceblink/sendmer/actions/runs/50581304675)和 [PAKE 运行](https://github.com/bruceblink/sendmer/actions/runs/50581304644)。对应配置预检中的配置作业通过，见[预检运行](https://github.com/bruceblink/sendmer/actions/runs/50581304672)。

## 4. 邀请 workspace 边界

`adapters/invitation` 是独立 workspace。默认构建和 `core-transfer` 组合分别验收；共享源码不能把 `pakery-spake2` 的 `test-utils` 带入正常依赖图。`tests/pake-prototype` 也是独立 workspace，用于保留原 PAKE 与 Core 组合回归。第一项不增加 Cargo 依赖、workspace 成员、feature 或根包公开 API。

变更共享源码后，检查两个独立 workspace 和根包。只通过适配器默认构建，不能证明根包及 Core 组合仍兼容。候选 schema 3 必须由测试构建隔离；不得依靠默认 feature 或独立 workspace 名称推断它不能进入发行构建。

## 5. 原始 GET 编码字节的历史验收范围

[62 号计划](62-e132c-exit-e132d-plan.md)第 3 节第 53–55 行要求使用真实 Provider 观察第二次请求的缺失范围，并验证签名篡改、重放、其他目录或会话、期限、拒绝、撤销及旧 provider 槽竞争。该范围定义了请求值和缺失范围的一致性，没有要求捕获 QUIC GET 编码字节。因此，原始 GET 编码字节不是该计划列出的 E13.2-D 退出条件。

现有测试提供真实请求的解码值。观察器在 iroh-blobs 解码 Wire 请求后记录完整 `GetRequest`，[92 号记录](92-e132d-wire-get-observer.md)第 10–11 行说明了观察点和记录内容。[93 号记录](93-e132d-candidate-wire-sequence.md)第 9–12 行核对真实请求的顺序、连接和缺失范围，并明确区分解码值与原始网络帧字节。[95 号记录](95-e132d-typed-wire-evidence.md)第 7–11 行说明测试把解码后的 `GetRequest` 放入 JSON 快照，再反序列化并比较完整值。实现见 [ProviderRequestObserver](../src/core/provider_observer.rs)、[恢复范围测试](../tests/cli/recovery_ranges.rs)和 [CandidateWorker 请求快照测试](../shared/invitation/adapter/bootstrap/recovery_profile/tests/capability_binding/live_control/registry_control/worker/consume/candidate/wire_requests.rs)。这些记录验证 Provider 收到的请求语义及其与独立缓存缺失范围的一致性。JSON 快照字节属于测试记录格式。

独立证据缺口仍是 QUIC 数据传输中应用协议 GET 的编码字节。若后续需要这类证据，应另开切片，先定义捕获层、帧和负载边界、字段编码、请求顺序及截断和无效输入的预期结果，再用真实发送路径捕获并与独立向量核对。[90 号记录](90-e132d-candidate-worker-resume-bao-ranges.md)第 12 行也说明，BAO 导出范围不能证明完整序列化 GET 请求或原始帧编码。第 2 节第 6 项的控制帧截断与乱序验收针对邀请 TCP 控制帧，和 QUIC GET 编码属于不同证据范围。

## 6. 回退边界

- 第一项代码只涉及共享 `Offer` profile 字段、固定编解码委托、候选构造/解析和对应测试。回退时只撤销该项代码与测试，不改 Legacy schema 2 字节、现有公开方法或此前已验收的 E13.2-D 记录。
- 本项不分配生产 profile，不开放网络路径、监听器、CLI 选项、配置或目录恢复。后续每项都须按自己的验收边界实施。
- 若本设计被否决，只调整本文和 `docs/MAINLINE.md` 当前执行位置。保留 70、71、72、97 及其他已验收历史记录。

## 7. 第二项生产 profile 与控制帧验收

- schema 4 与 `SMI5` Kind/长度、阶段顺序、v2 签名用途和兼容拒绝规则已按 [99 号设计](99-e132d-production-bootstrap-profile.md)冻结。候选 schema 3 与 `SMI4` 仍未分配为生产协议。
- Windows Rust stable 1.100.1（`x86_64-pc-windows-msvc`）根 workspace fmt、全功能 check、strict Clippy、构建和全量测试通过；全量测试为 579 passed、0 failed、12 ignored。十项精确 bootstrap/control 专项通过；`invitation_design` 补验为 1 passed、0 failed、0 ignored。
- 独立 invitation workspace 默认配置 129 passed、0 failed、0 ignored；`core-transfer` 为 173 passed、4 ignored；`cli-candidate` 库为 173 passed、4 ignored，CLI 单测 7 passed，集成测试 3 passed。三种配置 all-target check、test、strict Clippy 和 fmt 均通过。PAKE 原型为 83 passed、2 ignored，fmt 和 strict Clippy 通过。Python 固定向量 17/17 帧头与 Offer/Context/capability/negotiated v2 向量通过；257 文件代码规模检查通过。
- 这是本机验收。本切片未核验远端 CI，也未运行跨平台生产接入验收。该项没有接入真实 SMI5 Registry/Worker/Provider/Core 路径，生产目录恢复仍禁用。
- 下一项为可信本地 profile 选择与真实 Registry 绑定。验收需验证受控内部选择与现有 Legacy 默认行为，之后再实现真实会话能力交换及 Core 结算。

[返回主线索引](MAINLINE.md)
