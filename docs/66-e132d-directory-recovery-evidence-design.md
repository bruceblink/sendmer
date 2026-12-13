# E13.2-D：目录恢复证据设计与真实缓存观察原型

状态：设计及测试切片已验收（2026-12-13，第 6 节）。
基线 main 3c16bac96016283e07ff700636afd91bafa07c63，
Git Tree e7b5606f3df09e83a6749f480319b1fcc64382da。
[阶段计划](62-e132c-exit-e132d-plan.md) · [前置授权验收](65-e132d-directory-authorization-boundary.md) ·
[核心合同](plan/02-core-contracts.md) · [威胁模型](53-e132-directory-invitation-threat-model.md)。

## 1. 已有实现与新设计边界

现有 ReceiveRecoveryEvidence 只绑定已批准单文件；eligible_failure 只接受单文件、
无活动 staging 且 Transferring 阶段可重试 Timeout。原严格失败清理、重新取得租约、
Ticket 摘要及输出/缓存路径复验保持不变。目录 receive_expected_directory 使用 Disabled，
发送端 read_delivery_reply(false)，因此尚无生产目录恢复凭证或签名恢复授权。

目录 HashSeq 的 local_bytes 包含根序列、集合元数据和清单。只用集合非零字节数
不能证明已有文件载荷。目录恢复必须单独核验实际文件载荷，保持完整缓存重新保存、
取消后缓存保留、失败恢复资格及签名许可的职责区分。

## 2. 本地缓存观察原型

本切片只增加测试构建中的 DirectoryCacheObservation，不暴露生产 API，不发起网络恢复。
调用者必须已持有实际缓存独占租约。原型依次执行：

- 在读取完整根、集合元数据和 TM1 清单前检查真实 Store 的 Complete 状态、
  已批准文件数加两个哈希对应的根长度、既有元数据/清单上限及准确清单长度。
  复验实际 BLAKE3 内容，使用现有目录摘要/规范化清单验证器核对所有批准字段。
- 按实际集合条目映射清单的批准载荷名称和尺寸，拒绝多余、遗漏或重复映射。
  集合缺失请求必须与各 Raw Blob 缺失请求逐条相同，根、集合元数据和清单无缺失。
  使用实际已验证 Raw Blob 数据计数，重复内容按逻辑文件槽计数，溢出失败关闭。
- 仅接受 0 < verified_payload < approved_total 且实际集合未完成的观察结果；
  只有元数据、完整缓存及摘要变化均不满足。比较完整目录期望、实际载荷字节数
  和精确 GetRequest；重新打开后必须完全相等，范围变化不视为原观察。
- iroh-blobs 0.103.1 的 Bitfield 只有末 BAO 块验证后才返回 validated_size。
  真实取消测试中 Partial.size 为 None，但已验证部分数据存在。
  原型对无验证尺寸的情况只允许有限、完整的 1024 字节非末块，所有范围必须处于批准尺寸内，
  精确字节数必须与 Store 报告一致；不把未知实际总尺寸视为已验证。
  末块、开放范围和越界数据拒绝。已验证尺寸存在时必须等于批准尺寸。
  后续生产重试仍须执行现有实际远端目录尺寸、清单与映射预检，不能用本地观察替代。

本原型不是失败恢复资格凭证：真实取消缓存可用于观察验证，但不能因此获得新的网络授权。

## 3. 后续生产接口与签名设计合同（候选）

先实现与单文件证据类型隔离的不可克隆目录本地凭证。必须绑定全部
ReceiveDirectoryExpectation、原 Ticket 摘要、同一规范输出/缓存目录、实际缓存 entry
及第 2 节精确范围证据。捕获限于已批准目录实际可重试空闲超时、无活动 staging、
有效部分载荷、无取消信号；实际 endpoint/store/缓存严格结算成功且重新取得租约、
复验一致后才可产生凭证。用户取消、永久错误、元数据错误、完整缓存、零有效载荷、
过期/撤销及任一严格结算失败不能获得恢复资格。只保存内存证据，不增加可持久化的授权。
消费前再次检查 Ticket、期望、路径及独占租约内的实际范围，在任何网络请求前失败关闭。
必须为完整观察设置整体资源、时间和范围预算，不给每个文件无限重复扫描或超时。
本原型只验证小规模实际 Store，不证明生产观察总成本有界；预算与 strict cleanup
接入必须在下一候选实现和测量。

目录适配器必须随后使用原认证会话、双方身份、邀请 ID、尝试 ID、完整目录摘要、
原双边批准、原加密 Ticket 绑定及绝对期限，设计独立用途域的签名请求/许可。
不复用单文件消息语义，不扩展已发布单文件签名格式或自动降级。
签名许可至多一次、仅在原 provider 槽实际释放后签发，原连接、期限及撤销状态仍有效。
Core 证据本身不提供授权，adapter 完成签名验证后才能消费一次凭证。
签名域、消息字段、精确编码与兼容性尚待独立设计审查，不在本切片冻结 wire。
保留真实旧槽竞争、失败、过期、撤销、错误身份/摘要、重放、取消、缓存变化及
实际第二 GET 等于批准缺失范围的端到端验收。不得提前进入 E13.2-E。

## 4. 实际本地证据与限制

Linux Sprite、锁定依赖离线执行：

    cargo test --locked --offline --no-default-features --features manifest,persistent-recovery --lib directory_recovery_ -- --nocapture
    cargo test --locked --offline --no-default-features --features manifest,persistent-recovery --lib checked_directory_cancellation_preserves_real_partial_cache -- --nocapture
    cargo test --locked --offline --no-default-features --features manifest,persistent-recovery --lib
    cargo clippy --locked --offline --no-default-features --features manifest,persistent-recovery --lib --tests -- -D warnings
    cargo clippy --locked --offline --no-default-features --features manifest --lib --tests -- -D warnings

真实 FsStore 种子验证：集合非零字节但无载荷拒绝；加入一个真实文件后获得观察，
关闭 Store、保留并重新取得独占租约后观察相等；六个批准字段分别变化拒绝；
增加第二文件后精确缺失请求变化，完整缓存拒绝。该种子不是一次真实失败会话。
另有未知尺寸非末块边界专项，以及 PR #73 的真实 Provider 取消组合测试：
首文件 65,536 字节完整，第二文件 524,288/4,194,317 字节已验证，
原型计数与真实 Blob Store 一致，缺失 GetRequest 与后续显式 Core 接收实际请求完全一致。
两项新专项、真实组合测试及完整 Core 252 passed、0 failed、2 existing ignored，
两种 feature 严格 Clippy、Rustfmt、219 个代码文件规模及 diff 检查均通过。

初始构建两次触及外层期限，后续发现并修复集合迭代器借用和范围类型推导错误。
初始原型要求部分 Blob 必须提供完整验证尺寸，实际取消组合测试失败；
检查锁定 iroh 源码后增加非末块范围的保守验证及独立边界测试。
另修复 Clippy 的切片及整除表达式建议；准确修订代码重新编译并通过上述回归。
不将初始错误写成通过，不改变生产代码、恢复语义、Feature、依赖或 CI。

## 5. 验收门禁

仅 Core 测试与 Markdown 改动，选择同仓库 ci/full- 分支执行全量常规 20 项，
共享邀请代码未变，PAKE/发布演练不适用。核对实际跨平台专项及真实取消组合日志、
审查、Rebase 和独立日常 main 8 项。审查和主线验收后才接入生产凭证。
正式版本保持 v0.14.1，不发行。

## 6. 最终验收

候选 79017ff288b8b0535042a370c8fcad3d5146ffc4，
Tree a0cd76977197d1feb326a41909687e9de1e1e8a9。
[全量常规 CI 20/20](https://github.com/bruceblink/sendmer/actions/runs/49121346946) 首次通过。
[PR #76](https://github.com/bruceblink/sendmer/pull/76) Rebase 合并为
7cf53aa9b86439161f7a92e9a66ae2af1cc42b24，Tree 与候选一致；
[独立日常 main 8/8](https://github.com/bruceblink/sendmer/actions/runs/49122520279) 首次通过。
仅 Core 测试及文档变更，PAKE 与发布演练不适用。

候选五个 stable 平台的两项恢复观察测试与真实取消组合测试均实际通过：
[Linux GNU](https://github.com/bruceblink/sendmer/actions/runs/49121346946/job/151103136431)、
[Linux ARM64 GNU](https://github.com/bruceblink/sendmer/actions/runs/49121346946/job/151103136614)、
[macOS ARM64](https://github.com/bruceblink/sendmer/actions/runs/49121346946/job/151103136669)、
[Windows GNU](https://github.com/bruceblink/sendmer/actions/runs/49121346946/job/151103136605)、
[Windows MSVC](https://github.com/bruceblink/sendmer/actions/runs/49121346946/job/151103136567)。
独立 main 的 [Linux GNU](https://github.com/bruceblink/sendmer/actions/runs/49122520279/job/151106829960)、
[macOS ARM64](https://github.com/bruceblink/sendmer/actions/runs/49122520279/job/151106829696)、
[Windows MSVC](https://github.com/bruceblink/sendmer/actions/runs/49122520279/job/151106829849)
实际执行并通过三项测试。下一生产 Core 候选见 [67](67-e132d-directory-core-recovery-evidence.md)；
保留本设计中的授权和资源边界。
