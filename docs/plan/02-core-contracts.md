# 02 核心接口与安全契约

## 4.1 生命周期、取消与资源所有权

- `SendHandle` 是发送会话的 opaque 所有者，负责 `status`、`cancel` 和 `close`；兼容用旧 API
  不应成为新消费者的首选。
- `SendHandle::cancel` 是主动撤销：它先唤醒并停止 provider，再关闭 router，因此旧 Ticket
  只在 router 存活期间有效；Ticket 是 bearer capability，不代表账号、持久 ACL 或撤销列表。
- sender 关闭时依次停止 router/progress/store，释放文件句柄后再删除临时目录。生产邀请使用 checked close/cancel，要求实际资源结算和目录删除均成功；保持旧直接 Ticket close/cancel 兼容语义。参见 [严格结算](../45-invitation-checked-settlement.md)。
- receive 取消、失败和成功都必须有单一终态；清理失败保留原始业务错误并附加清理上下文。
- 单个接收方完成或中止不会终止整个 sender 会话，CLI 默认持续共享到用户主动停止。
- 启用 manifest feature 时，SendHandle::manifest_summary 返回同一次 TM1 导入产生的根类型、条目数、文件数、payload 总字节、清单字节数和清单 SHA-256。非 TM1 发送返回 None。邀请适配器使用这份 Core 结果建立目录摘要。
- TM1 目录根下最多允许 100,000 个条目。路径最多允许 256 个组件，包含根组件。Core 在创建发送端点和临时存储前检查 TM1 条目数及路径深度。E13.2-C 已验收的 PR #66 同时在同一有界扫描中拒绝静态符号链接及非目录/普通文件的特殊文件，即使没有配置可选文件数或字节上限。预检错误为 `invalid_input/preparing/nonretryable`；公开消息不包含原始路径。正式导入扫描使用新鲜元数据复验类型，并保留原有结构、路径、内容指纹和资源检查；不承诺消除所有并发文件系统替换竞争。目录邀请还必须配置文件数和总字节数上限。旧 Legacy 默认路径不变。见 [58](../58-e132-tm1-source-preflight.md)。
- 目录邀请摘要固定为 99 字节。DirectorySummary::decode 在接收确认前检查版本、长度、数量关系和本地配额，摘要 SHA-256 覆盖完整编码。
- 目录确认使用独立摘要帧和 DirectoryConfirmationView。发送方、接收方和一次性授权都验证同一目录摘要，单文件确认帧保持原长度和调用方式。
- 发送端 Ticket 只来自持有原始 `SendHandle` 的 worker。目录交付在调用 Core 前核对 Ticket 根哈希。
- 目录邀请启用持久缓存时，Core 在绑定接收端点和创建缓存前检查缓存目录与输出目录是否重叠。Core 在导出前再次检查目录位置。预检失败返回 `invalid_input`，不创建输出目录或缓存目录。
- 启用 `manifest` 时，内部适配器入口 `receive_expected_directory` 使用 `ReceiveDirectoryExpectation` 核对 Ticket 根哈希、TM1 目录根、条目数、文件数、文件总字节数、清单字节数和 SHA-256。首次探测时，Core 将集合哈希序列限制为批准的文件数加两个哈希，分别留给集合元数据和 TM1 清单。探测使用子数据块的末块核对长度。Core 在请求完整清单前核对报告长度，在批量下载文件内容前核对实际清单、载荷映射和规范化编码。清单条目按编码路径排序，根目录只出现在 `root` 中。使用完整本地缓存时，Core 在读取清单前核对集合文件数和清单字节数，在原子导出前核对摘要、编码及载荷映射。零文件和零字节均按精确值处理。核对失败时返回 `remote_rejected`，接收端不提交目录或签发回执。

## 4.2 接收、路径和数据完整性

- 下载阶段在同一次 receive 中复用已验证范围，并按策略重连；连接、元数据和下载空闲超时均
  可配置，未配置时保持底层默认行为。
- 导出先写入输出目录内的 staging，确认全部 `Done` 后再提交最终根；流提前结束视为失败。
- 冲突策略固定为 `fail`：已有文件、目录或符号链接不覆盖、不合并、不自动重命名。
- 导出提交使用平台 no-replace 原语；路径 traversal、绝对路径、symlink 逃逸和多顶层根均拒绝。
- Legacy Collection 只表示常规文件。空目录、空子目录和符号链接在 Legacy 发送端明确拒绝，不静默丢失。显式启用 TM1 可表示空目录及可移植元数据；符号链接和特殊文件仍按现有安全规则拒绝。参见 [TM1 设计](../V0_10_MANIFEST_DESIGN.md) 和 [当前用户契约](../../README_ZH.md)。

## 4.3 上传速率上限

- `SendOptions::max_upload_rate_bytes_per_sec` 和 CLI `--max-upload-rate` 接受非零 bytes/s；未设置
  表示不启用 throttle 路径。
- provider 的 throttle 事件按实际 chunk `size` 在一个共享时间线中调度，所有接收方共享同一
  sender 总上限。
- 限速只覆盖文件 payload，不承诺包含 Bao、QUIC 或 relay 开销；拥塞、磁盘和对端速度可以让
  实际吞吐低于配置值。
- 本版本不提供每个 peer 独立配额、运行中动态调速或接收端 sleep 限速。

## 4.4 事件信封与结构化错误

事件 schema `1` 的稳定字段如下：

| 字段 | 规则 |
| --- | --- |
| `schema_version` | 固定为 `1`，它不是 crate 版本 |
| `session_id` | 独立随机 128 位标识，不从 ticket、hash 或网络身份派生 |
| `sequence` | 每个会话从 `1` 严格递增，消费者以它判断顺序 |
| `timestamp_ms` | Unix epoch 毫秒，仅用于展示和跨进程关联 |
| `role` | `sender` 或 `receiver`，同一会话固定为首条事件的角色 |
| `phase` | `preparing`、`connecting`、`metadata`、`transferring`、`exporting`、`finalizing` |
| `event` | `started`、`progress`、`file_names` 或唯一终态 |

`completed`、`failed`、`cancelled` 三种终态互斥且只发出一次。公开错误码包括
`invalid_input`、`connection_failed`、`timeout`、`remote_rejected`、`transfer_interrupted`、
`target_conflict`、`filesystem` 和 `internal`。事件不得包含完整 ticket、绝对路径、私钥、
relay token 或底层连接标识。`file_names` 只能携带使用 `/` 分隔的相对逻辑路径；空组件、`.`、
`..`、绝对路径、Windows 驱动器限定路径（drive-qualified path）和反斜杠名称会在事件发射、
反序列化或 JSON 序列化前拒绝，拒绝信息不回显原始名称。核心 tracing 的失败与清理诊断只记录
稳定的阶段、错误类别、重试属性和尝试次数，不记录源路径、输出路径、ticket 或底层连接错误文本；
发送模式、规模和进度等非敏感运行元数据可以保留。

## 4.5 持久接收缓存

- 未显式配置缓存时使用进程级临时 store，结束后清理；显式启用时按内容 hash 和 blob 格式
  选择缓存条目。
- `manifest.json` 只保存布局/schema 版本、缓存键、创建或刷新时间和 TTL；不保存完整 ticket、
  发送方地址、最终绝对路径或 GUI 历史。
- 同一条目使用非阻塞排他锁；缓存根维护锁和条目锁遵循固定顺序，进程崩溃后由操作系统
  释放句柄。
- 失败、超时或取消后保留已验证数据；后续进程通过 `local().missing()` 请求缺失范围；成功
  原子导出后删除对应条目。
- prune 只删除已过期、schema 已知且未被占用的条目；活动、损坏、未知或未来 schema 数据保留。
- `recovery.json` 是 schema 1 的辅助记录，绑定缓存键、更新时间、传输总字节数和
  RecoverySnapshot。区间坐标按根 hash sequence、collection metadata、各子 blob 的顺序展开，
  使用实际缺失 BAO chunk 的补集，末块裁剪至已验证尺寸；processed_bytes 仅是进度记录。
  旧快照仅在 TTL、角色、键、schema、范围和终态有效且范围仍被当前 store 覆盖时作为可信摘要。
  恢复请求始终由 iroh store 生成，不根据快照跳过数据。新接收生成新事件会话 ID。
- 快照最多 1 MiB、8192 个区间；周期检查点约每秒一次，并在重试和终态时刷新。
  条目锁内同目录临时文件同步后原子替换，Unix 额外同步目录；不保证所有平台断电持久性。
  不支持的快照 schema 保留至条目正常清理，损坏的受支持快照可重建，快照错误不删除 blob。
  环境变量 `SENDMER_DISABLE_RECOVERY_SNAPSHOT=1` 禁用快照读写，不禁用持久缓存。
- 跨进程恢复仍要求有效 ticket；存在缺失数据时需要可重新连接的发送端。已完整缓存可以重新导出，
  但不提供任意内容的离线下载或永久会话。


### E13.2-D：目录 Core 恢复证据（已验收，未接入邀请）

在 manifest 与 persistent-recovery 同时启用时，内部受信适配器接口
receive_expected_directory_recoverable 返回原始接收结果与可选 DirectoryRecoveryEvidence。
普通 receive_expected_directory 保持原行为。目录凭证类型与单文件凭证隔离、不可克隆、
仅存于内存。仅对批准目录的失败、可重试 Transferring 空闲超时、无活动 staging、
已存在持久缓存租约的情形尝试捕获。要求严格 endpoint/store/cache 结算成功、重新取得独占租约
且实际观察完全相同；调用方取消或路径变化不产生凭证。原始失败仍为主要结果。
凭证绑定完整 ReceiveDirectoryExpectation、原 Ticket 摘要、输出/缓存路径解析结果、
缓存条目及实际已验证文件载荷与精确缺失 GetRequest。只存在元数据或完整载荷时拒绝凭证。

每次观察最多批准 1024 个文件、4096 个清单条目、累计 8192 个缺失范围边界、
既有 8 MiB 清单及 3,200,032 字节根/集合元数据上限，并使用 3 秒整体异步观察超时。
超限只拒绝可选证据，不改变普通接收的配额、缓存保留或默认超时。
这些限制不构成 iroh 内部临时分配上限、同步解析硬实时保证或大目录性能验收。

resume_expected_directory 按值消费原目录凭证，不返回下一凭证；
核对相同 Ticket、解析路径和新独占租约下的实际范围后，才进入原目录远端预检及数据请求。
同一可信本地调用不等于网络许可。当前生产邀请仍使用原直接检查入口并拒绝 ResumeRequest；
适配器只有在后续独立签名设计、原会话及 provider 槽验收后才能调用消费接口。
现有单文件语义不变。参见 [67](../67-e132d-directory-core-recovery-evidence.md)。

目录签名消息原型采用独立用途域、固定角色与用途、完整 99 字节目录摘要、原 Context、
双方批准及原加密 Ticket 信封 SHA-256、固定序号 1；许可绑定原请求签名。
精确 473/537 字节编码、固定向量及兼容边界见 [68](../68-e132d-directory-resume-signature-design.md)。
仅测试构建可用，生产帧、权限、许可状态机和现有单文件协议不变；
密码学验签不等于真实 Core 失败证据或原会话一次消费。PR #78 已完成候选与独立 main 验收。

[69](../69-e132d-directory-resume-authorization.md) 测试专用组合从原目录交付对象构造签名绑定，
验证后复用原 Registry 原子单次许可；接收端按值消费 pending grant 验证状态。PR #79 已完成候选及独立 main 验收。
[70](../70-e132d-directory-resume-capability.md) 仅测试双方显式意愿、独立签名用途、固定记录及兼容性。PR #80 已通过全量候选及独立 main 验收。
[71](../71-e132d-recovery-bootstrap-profile.md) 验证独立 bootstrap profile、实际 TCP PAKE 确认及旧帧拒绝，仅测试构建。PR #81 已通过全量候选及独立 main 验收。
[72](../72-e132d-authenticated-capability-binding.md) 从实际 PAKE 确认状态组合原目录批准、加密 Ticket 和双方能力记录，测试独立 663/727 字节签名用途；PR #82 已通过全量候选 CI 并合并。

[99](../99-e132d-production-bootstrap-profile.md) 冻结后续目录专用 Offer schema 4、SMI5 控制帧、Kind/长度、阶段顺序及能力/request/grant v2 签名编码。固定向量、test-only 帧/兼容性检查、邀请 workspace、PAKE 原型和 Windows MSVC 根 workspace 本地验收均已通过；根全量测试为 579 passed、0 failed、12 ignored。该切片未核验远端 CI，也没有接入真实 Registry、Worker/provider 结算或 Core 恢复，不开放生产入口，不改变 SMI3 单文件邀请。下一项是可信本地 profile 选择与 Registry 绑定。
[73](../73-e132d-live-control-lifecycle.md) 通过原 TCP 实际传输批准、Ticket 和能力记录，复用原 Wire 与真实 connection/KSF 租约；PR #83 已通过全量候选 20/20、PAKE 4/4 及独立日常 main 8/8、PAKE 1/1。
[74](../74-e132d-registry-control-ownership.md) 将原真实 Registry publication、PAKE permit、Session、双方批准、绝对期限及撤销与同一控制连接绑定；PR #84 已通过全量候选 20/20、PAKE 4/4 及独立日常 main 8/8、PAKE 1/1。
[75](../75-e132d-worker-provider-slot.md) 在同一测试会话复用实际 Worker、真实 TM1 Ticket、provider 槽等待和严格结算；PR #85 已通过全量候选 20/20、PAKE 4/4 及独立日常 main 8/8、PAKE 1/1。
PR #86 [76](../76-e132d-live-signed-grant.md) 已验收发送端签名请求、真实 Worker 槽、原 Registry 单次 grant 及取消不生成凭证；攻击者测试 peer 的有效签名不证明真实 Core 失败。PR #87 [77](../77-e132d-honest-directory-recovery.md) 已验收 root 测试专用实际 Core 超时凭证、验签后消费及独立第二次 GET 核查。PR #88 [78](../78-e132d-honest-receiver-revocation.md) 已验收合规接收端许可前及验签后但 Core 消费前撤销，原缓存缺失范围不变且无第二次 GET。PR #89 [79](../79-e132d-denied-invalid-directory-grant.md) 已验收有效请求后的发送端拒绝及实际错误签名许可，拒绝终结原交付，篡改许可不回滚已消费的 Registry grant。PR #90 [80](../80-e132d-running-directory-revocation.md) 已验收实际第二次缺失范围 GET 执行中撤销原控制、取消 Core 并等待实际结算。PR #91 [81](../81-e132d-second-directory-timeout.md) 已验收原控制保持存活时第二次实际可重试 Transferring Timeout，已消费凭证不返回新凭证，Registry 拒绝追加许可，无第三次 GET。PR #92 [82](../82-e132d-directory-receipt.md) 已验收真实恢复后原用途 6 签名收据及 Registry 完成结算。PR #93 [83](../83-e132d-invalid-directory-receipt.md) 已验收真实恢复后的错误签名收据和失败结算。PR #94 [84](../84-e132d-receipt-revocation.md) 真实恢复后的有效收据验签与交付完成之间 Registry 撤销已通过候选 CI 并合并，独立 main 8/8、PAKE 1/1 通过。PR #95 [85](../85-e132d-candidate-worker-receipt.md) 已验收真实 CandidateWorker 普通目录接收后原收据成功结算与 Registry 撤销取消对照。PR #96 [86](../86-e132d-worker-receipt-control-close.md) 已通过候选及独立 main 验收，验证有效原收据验签后原控制连接关闭并实际取消结算。PR #97 [87](../87-e132d-directory-recovery-fixture-stall.md) 修正 root 恢复测试夹具停顿与复用请求标识，已通过候选及独立 main 验收。PR #98 [88](../88-e132d-posix-candidate-worker-recovery.md) 验证 POSIX 真实 CandidateWorker 超时、原签名许可恢复和收据结算，已通过候选并合并，独立 main 验收通过。下一候选 [89](../89-e132d-candidate-worker-invalid-recovery-receipt.md) 验证恢复后无效收据导致 Worker 取消结算；尚不能证明实际 Worker GET 精确范围或 Windows 恢复，生产目录恢复入口禁用。


## 5. 安全邀请边界

已发布 E13.1 仅允许交互式单普通文件，完整指纹通过独立可信渠道核对；六词短口令不替代定位或信任。双方明确批准后交付真实加密 Ticket；显式双方 opt-in 的签名恢复至多一次，绑定原会话、身份、授权和原期限，不提前释放 provider 槽或扩大权限。单独的直接 Ticket/二维码仍是 bearer capability。生产参数、错误脱敏、资源和撤销边界以[安全审查记录](../39-invitation-security-boundaries.md)、[严格结算](../45-invitation-checked-settlement.md)及[发布版用户契约](../../README_ZH.md)为依据。未取得独立第三方审计证据，不宣称已完成外部密码学审计。

[返回主线索引](../MAINLINE.md)
