# 邀请设计、原型与早期授权历史

> 历史快照，仅供追溯，不是当前执行指令。
> 来源：main 4e945767595e5347fd8662012b8b8abaefeff946 的 docs/MAINLINE.md 第 473–874 行。
> [当前主线索引](../../MAINLINE.md) · [历史索引](../90-history-index.md)

---


## 1.4 吸收 LocalSend 与 croc 的产品能力

LocalSend 的优势集中在附近设备发现、设备指纹、无外部服务的局域网传输、接收前确认和多种发现
回退路径。其公开协议 v2.2 使用 UDP multicast announcement、HTTP 注册和 HTTPS 证书指纹，
并要求应用处理发现失败、设备自发现和身份确认。[LocalSend 产品说明](https://github.com/localsend/localsend#how-it-works)
和 [LocalSend Protocol v2.2](https://github.com/localsend/protocol/blob/main/README.md)

croc 的优势集中在短口令、PAKE 端到端加密、relay fallback、IPv6 优先、代理支持、断点恢复、
多文件传输、自托管 relay、浏览器接收和短文本发送。[croc README](https://github.com/schollz/croc)
和 [croc Web 说明](https://github.com/schollz/croc/blob/main/web/README.md)

吸收这些能力时使用以下边界：

- sendmer Core 继续负责 iroh 传输、ticket、BLAKE3、manifest、恢复、原子导出和结构化事件。
- AlterSendmer 负责附近设备列表、设备指纹展示、用户确认、QR、短口令输入、历史和视觉反馈。
- 短口令只作为受保护邀请的输入。它不能直接替代 ticket，也不能把未认证的局域网发现结果当作
  可信设备。邀请设计需要绑定会话、设备身份、用途和过期时间，并通过 PAKE 或等效安全机制保护。
- LocalSend 的 multicast discovery 作为独立适配器评估。发现消息不包含完整 ticket、文件名、
  私钥或长期身份。发现结果必须经过用户确认和设备指纹核验。
- croc 的 relay fallback、IPv6/IPv4 路径选择、代理和自托管 relay 运维作为连接能力评估，
  复用 iroh 的公开配置，不复制 croc 的 relay 协议。
- 浏览器接收、短文本和批量输入先做产品与安全评估。文件校验、路径安全、缓存和恢复继续复用
  sendmer 已有流程。

新的生态方向分为四个可验收阶段：

| 阶段 | 负责组件 | 目标 | 进入条件 | 退出证据 |
| --- | --- | --- | --- | --- |
| E13.1 邀请与确认 | sendmer 侧契约与适配器评估；客户端独立验收 | 设计短口令、QR、ticket 保护、设备指纹和接收确认 | 威胁模型、过期规则、重放处理和错误文案明确 | 普通设计/代码审查、协议及状态机测试、适用 CI；下游 UI 独立验收 |
| D13.1 局域网发现 | AlterSendmer adapter | 支持 multicast、HTTP 回退和手工地址，显示设备指纹 | E13.1 通过，平台网络权限和隐私边界明确 | 两台设备发现、确认、拒绝、过期和回退测试 |
| W13.1 浏览器与文本 | 独立 web adapter | 评估浏览器接收、短文本和 QR 入口 | 文件大小、内容保密、浏览器权限和存储边界明确 | 浏览器端到端测试、兼容矩阵和运维成本报告 |
| O13.1 relay 与互通 | sendmer operations | 固定自托管 relay、代理、IPv6/IPv4 和互通方案 | 连接路径、身份保护、限额和日志字段已冻结 | relay 健康检查、跨网络测试和回退说明 |

当前先做 E13.1。先完成 sendmer 侧可执行契约及密码方案的普通设计/代码审查，
再决定生产邀请适配器边界与 D13.1 入口。未经参数确认及适用测试的密码或发现功能
不进入默认构建，也不改变现有 ticket 传输流程。独立客户端的真实 UI 验收不作为本阶段
sendmer 测试模型的门禁。

E13.1 设计草案见 [`01-invitation-confirmation-design.md`](../../01-invitation-confirmation-design.md)。当前
已冻结威胁模型、邀请信封、生命周期、回退路径和错误文案。协议样例已放入
`tests/fixtures/invitation_*_v1.json`，并通过 `python3 tests/validate-invitation-design.py` 和
`cargo test --locked --all-features --test invitation_design`。PAKE 实现选择、参数确认及真实互操作证据仍是生产实现前的未完成项。内部预审记录见
[`02-invitation-security-pre-review.md`](../../02-invitation-security-pre-review.md)。
低保真交互原型见 [`03-invitation-ui-prototype.md`](../../03-invitation-ui-prototype.md)。

**E13.1 生命周期契约切片（2026-12-08）**：新增测试专用 Rust 模型
`tests/invitation_lifecycle.rs`，验证单调时钟有效期、一次只允许一个认证尝试、
滚动 60 秒最多 5 次已准入尝试、累计 20 次认证失败撤销、会话身份绑定、
发送方先确认与接收方确认、任一方拒绝、同一发送方锁下并发接受仅一次成功、
同一会话的可重试失败/取消恢复、终态和关闭撤销。此前文档中的“每个邀请最多 5 次失败”
与累计 20 次撤销矛盾，按 5 次/60 秒及 20 次累计失败的已记录规则明确测试语义；
准入窗口计数包含成功与失败尝试，阻塞或被拒绝的准入不启动认证。
这些规则仅作为候选状态契约，由本轮普通代码审查确认；密码方案与最终参数尚未冻结。
模型不实现 PAKE、QR 解析、真实 Ticket 交付、网络监听、密码学身份核验或 Core 取消。
成功、失败和身份为合成输入，不能将此测试作为运行时身份认证或协议安全证据。
生产实现还须处理认证超时、异步结果关联、加密交付失败以及密钥和 Ticket 生命周期。
已在 Linux x86_64、Rust 1.99.1 运行 12/12 状态机测试并通过该目标 Clippy。
[PR #21](https://github.com/bruceblink/sendmer/pull/21) 已完成普通代码复核及 Rebase 合并；
[候选 CI 47977037814](https://github.com/bruceblink/sendmer/actions/runs/47977037814)
和 [合并后 CI 47978184108](https://github.com/bruceblink/sendmer/actions/runs/47978184108)
均为 20/20 通过。合并提交 d9983c9603ac629cd5092c6ed911e3f015dcfc6d，
代码树 dbb8ad181c4ca00db320b3c62854664d9f1a9517。生产模块、依赖和公开 API 不变。

**E13.1 PAKE 原型切片（2026-12-08）**：按维护者最新方向，PAKE 与直接 Ticket 二维码
均保留。直接二维码仅是 bearer Ticket 的编码载体；短口令邀请通过 PAKE 协商，
双方密钥确认和用户确认后交付加密 Ticket。PAKE 不代替远端定位或 rendezvous。
独立候选契约见 [07-invitation-pake-prototype.md](../../07-invitation-pake-prototype.md)。
新增独立测试包 tests/pake-prototype，锁定 pakery 0.6.2 的 RFC 9382 P-256 套件，
复跑 RFC 第一个向量、独立上下文摘要，使用 Argon2id 口令标量候选、真实双向密钥确认
和 HKDF/AES-128-GCM 加密合成 Ticket 载荷。错误口令、六类上下文字段修改、旧确认、
畸形 share、密文/nonce/AAD 篡改及载荷上限均有回归。Linux x86_64、Rust 1.99.1
独立原型 9/9 通过，严格 Clippy 通过。候选包 publish=false，test-utils 与根生产
Cargo 依赖图隔离；未取得库独立安全审计证据，不宣称生产密码协议已经实现。
[PR #22](https://github.com/bruceblink/sendmer/pull/22) 已完成普通代码复核及 Rebase 合并，
[普通 CI 47980865501](https://github.com/bruceblink/sendmer/actions/runs/47980865501) 20/20、
[专项 CI 47980865809](https://github.com/bruceblink/sendmer/actions/runs/47980865809) 4/4 通过，
覆盖 Linux Rust 1.91 与 Linux/macOS/Windows stable。主线提交
`803d98353da4b7176701f30e26d85525ec1e4cf0` 与候选代码树一致。

**E13.1 控制通道原型切片（2026-12-08）**：复用隔离 PAKE 密码学实现，新增真实独立进程、
TCP 回环故障注入代理、预固定临时 Ed25519 公钥的持有证明和有界控制帧。
契约见 [08-invitation-pake-control-prototype.md](../../08-invitation-pake-control-prototype.md)。
按序验证双方 share 签名、cA、cB 和 transcript Ready 签名后才交付加密的合成载荷。
固定 9 字节头，严格限定版本、消息类型和长度，30 秒单调绝对截止时间，拒绝乱序、超长和截断。
14 场景真实进程矩阵重复 3/3 通过，共 42 场景；完整专项测试 13 项通过、1 项子进程专用
入口按设计 ignored。错误口令、上下文及身份签名修改、旧 MAC、确认修改与密文篡改均拒绝。
生产依赖、传输 API 和 Core 行为不变。真实公钥持有证明只针对测试框架预固定的公钥，
不代表发现结果可信；Ready 不是用户同意。
[PR #23](https://github.com/bruceblink/sendmer/pull/23) 已通过普通代码审查、普通
[CI 47983411069](https://github.com/bruceblink/sendmer/actions/runs/47983411069) 20/20
与 [PAKE 专项 CI 47983411039](https://github.com/bruceblink/sendmer/actions/runs/47983411039)
4/4，通过 Rebase 合并。主线提交 29b6ce3ad506699c05590fe50a2dec1b8fdb5f2f，
代码树 b6631cbe146f24f8bc0e5d0ee6f4999c42e539fc。

**E13.1 邀请授权整合切片（2026-12-08）**：将原生命周期实现提取为
`tests/support/invitation_lifecycle/mod.rs`，由根回归及隔离 PAKE 测试共用。
在真实跨进程控制通道接入完整 invitation_id、接收方公钥与 attempt_id 的准入和状态转换，
双密钥确认及 Ready 后增加双方角色签名的独立批准帧，绑定同一 transcript、预知合成摘要
和实际发送方批准；双方决定来自可信本地测试输入。发送方在一次性 accept 中核对授权和
单调截止时间后交付合成载荷，授权后交付失败进入不可重试终态。
隔离候选帧魔数升级为 SMI2，拒绝原不含批准的 SMI1；固定边界与 Core 不变。
契约见 [09-invitation-pake-authorization-prototype.md](../../09-invitation-pake-authorization-prototype.md)。
Linux x86_64、Rust 1.99.1 专项 28 项通过、1 项子进程入口按设计 ignored，
24 场景矩阵连续 3/3 通过，共 72 场景；共用生命周期模型 13 项通过。
过期和失败交付为确定性本地注入，尚未验证真实用户确认、加密摘要传输、跨连接持久邀请
或全局 KSF 准入。根和隔离包依赖锁定不变，不宣称生产邀请已完成。
[PR #24](https://github.com/bruceblink/sendmer/pull/24) 已合并，主线提交
fb68a93e15b67b03a4cbbc0ca1cfb420de6f1407。普通 CI 47996608144 首轮 Rust 1.91
工具链安装因 static.rust-lang.org TCP 连接超时失败，未修改代码或门禁，仅重跑失败任务，
第 2 次运行 20/20 通过；PAKE 专项 CI 47996608202 4/4 通过。完成当前提交直接代码复核，
额外自动代码审查当时尚未结束。合并后专项 CI 47999090632 4/4 通过。
合并后普通 CI 47999090630 首轮 Windows MSVC stable 失败（job 147249538408）：
恢复范围测试初始 GetRequest 数实际 3、预期 2，后续 PoisonError 是断言失败的次生结果。
仅重跑失败 job，第 2 次运行 20/20 通过；额外请求的真实类型和原因尚未查明，不记为代码修复。
后续需保留各阶段请求、完成/中止统计，区分元数据重试与重复数据请求，不放宽范围断言。

**E13.1 真实 Ticket 交付切片（2026-12-08）**：隔离测试包使用现有 send_handle 及
receive_with_limits_and_cancellation，发送进程持有真实 Ticket，父进程不取得票据。
新增独立摘要加密密钥、SMI3 有界摘要及签名完成回执；双方批准绑定实际解密摘要。
legacy Collection 131,085 字节单文件按精确配额（1 文件、131,085 字节）传输成功，
逐字节内容验证、原子导出结果及完成后接收缓存清理通过；实际 8 场景矩阵连续三轮 24/24。
错误口令、拒绝、密文篡改和 Ticket/hash 不符不启动 Core；回执篡改拒绝发送方成功。
本机专项 31 项通过、2 ignored（子进程入口、明确记录的 TM1 新复现）。
见 [10-invitation-pake-live-ticket-validation.md](../../10-invitation-pake-live-ticket-validation.md)。
根生产代码、依赖和 API 不变。[PR #25](https://github.com/bruceblink/sendmer/pull/25) 已合并，
主线提交 `ea89abeac214e7e7c6480e0c84c0fa0aef412acc`。
[普通 CI](https://github.com/bruceblink/sendmer/actions/runs/48059868267) 与
[PAKE 专项 CI](https://github.com/bruceblink/sendmer/actions/runs/48059868084) 合并后均通过。

**历史阻塞（PR #25）**：TM1 同样精确配额的真实传输返回 RemoteRejected / Metadata。
初步定位为 DownloadPlan 提前将 TM1 保留 manifest child 计入普通文件与 payload。
新增正向复现 control::live_tm1_exact_payload_quota 当前确实失败，不扩大配额、不认定通过。
下一优先独立 Core 修复验证元数据身份及有界开销，再准确核对 payload 配额；修复后将
TM1 复现恢复为正常测试。Windows 请求观测问题独立核查。仓库 Issues 禁用（创建工单返回
HTTP 410），暂以本计划及上述可核验日志跟踪，不更改仓库配置。
完成真实 TM1 验收后再推进生产适配器和 CLI；直接 Ticket 二维码保持独立，不修改客户端仓库。

**E13.1 TM1 精确配额修复切片（2026-12-08）**：基于上述合并提交，仅在原始 Collection
总量超限且至多一个有界 manifest 的扣除可能满足配额时，使用已验证 hash sequence 获取并
校验 Collection metadata 和唯一保留 manifest 的完整内容、大小、哈希及文件载荷映射。
Collection metadata 预检上限为既有 hash sequence 元数据字节上限，manifest 为既有 8 MiB 上限；
独立临时内存 Store 只用于解析，不写入持久缓存，不修改恢复布局、总传输字节或最终导出验证。
重复名称、重复保留项、非 TM1、畸形或超大 manifest、未声明载荷、实际大小不符均不得取得配额扣除。
首次下载与恢复使用相同的扣除结果；仍以实际普通文件数及字节限制判断准入，保留有界元数据重试、
连接与元数据超时分类。无 manifest feature 和未超限的原有路径不执行新预检。不扩大公开 API、
依赖或版本，不变更协议和客户端仓库。
Linux x86_64 / Rust 1.99.1：根全功能 300 项通过（含 3 文档测试），3 项既有 opt-in ignored；
专项 32 项通过，仅子进程入口 ignored，真实 TM1 精确配额复现已恢复为正常测试。
新增 3 项恶意映射单元测试与 2 项 CLI 集成测试，覆盖目录、空文件、超限拒绝与真实接收进程强杀重启、
重开 Store 的缺失范围、逐字节内容及缓存清理。普通及专项严格 Clippy、格式、无默认 feature 检查、
代码大小（123 文件）及自测、邀请样例、版本契约通过。Clippy 首轮发现两个单元素迭代器 lint，
仅修正该测试写法，随后 3 项相关单元测试复验通过；全量与专项日志来自该 lint-only 修正前的同一生产代码。
根全量日志 SHA-256 `17f1b848a54f2bd7b63488c414a14ce5423ed6ee1064941e3af99c3cb9c2151d`；
专项日志 SHA-256 `7e3009be4bd8f3246a418e538b396ef31ee9ec21771fea3a7a84a38804478a8c`；
修正后单元复验日志 SHA-256 `9d2d45bdfd4a446c9b9e32d1ecf076855a36a691a1e18eb3d6bda40f871ef14c`。
跨平台 CI、真实 relay/弱网及此前 Windows 偶发额外请求的独立修复不计入本地验收。
当前修复候选尚待远端适用 CI；后续生产邀请适配器与 CLI 仍须独立开发及验收。

**E13.1-A 邀请注册表与全局资源准入切片（2026-12-08）**：基于已经合并的 TM1 精确配额修复
[PR #26](https://github.com/bruceblink/sendmer/pull/26)，复用根测试与 PAKE 测试共享的邀请生命周期，
新增进程内候选注册表。候选契约见 [11-invitation-registry-admission.md](../../11-invitation-registry-admission.md)。
默认候选限制为 64 个记录、4 个认证工作槽、128 MiB KSF 预留与 20 次/60 秒全局准入；
每次 Argon2id 预留 64 MiB，因此最多同时 2 个许可。保留单邀请原有频率、失败次数及截止时间。
在统一状态锁内绑定实例、generation 和尝试，原子准入、结算和授权；工作许可不可克隆，
到期、撤销、清除记录或关闭均不能提前释放正在运行工作的预留。失败及 Drop 释放一次，
终态记录保留至原截止时间；旧会话及旧工作不得改变替换记录。
现有 PAKE 单连接发送方由可信进程入口创建注册表并登记邀请，控制协议显式接收共享注册表；
Gate 不得自行创建注册表或登记邀请。并行真实 KSF 测试使用同一 Gate 准入入口；
补充未知邀请、重复准入、撤销后失败结算及一次性授权回归。
修正 Gate 所有权前的候选实测记录：Linux x86_64 / Rust 1.99.1，根邀请生命周期和注册表测试
26/26 通过（含 13 项新增注册表测试），
隔离 PAKE 专项 46 项通过、1 项子进程入口按设计 ignored。根目标及专项严格 Clippy、格式检查、
代码大小（125 文件）及其 5 项自测通过。初次根目标测试发现全局频率限制与单邀请繁忙的错误
优先级断言不符，已明确全局准入限制优先，并复验通过；未降低准入限制。
根目标日志 SHA-256 `2da2eba570a80337ea82cb5910fb77904807216cfddb3873390a1327498ec0ed`；
专项日志 SHA-256 `a1f377100555cd12c368a7e99a9b57e1e163e4ff7ae2b2b5fcf11a5827f8489b`。
上述日志属于原候选，不作为 Gate 所有权修正后新提交的验收证据。
完整工作区、非 Linux 原生平台和 Rust 1.91 以修正后提交的 CI 结果为准。
当前仍为隔离候选：不宣称生产监听器、多进程限额、真实 RSS 上限或参数已验收。
该切片 [PR #27](https://github.com/bruceblink/sendmer/pull/27) 已 Rebase 合并；
主线 cdb27a8428ceb501efb403d99749b53000630415 的
[常规 CI 48191191284](https://github.com/bruceblink/sendmer/actions/runs/48191191284) 20/20 与
[PAKE CI 48191191281](https://github.com/bruceblink/sendmer/actions/runs/48191191281) 4/4 均通过。
后续生产适配器仍须独立验证实际监听器、资源基准、可信确认及已授权 Core 的取消联动。

**E13.1-A 有界发送工作所有者切片（候选，2026-12-09）**：复用已合并 Registry 和 SMI3
控制协议，建立测试专用发送所有者。候选连接槽上限 4，独立于已有认证工作及 KSF 预算；
已接入 socket 在启动线程前检查连接槽和 Gate，许可由工作持有，连接槽直到 join 才回收。
所有者关闭先禁止新准入、撤销可撤销记录，再关闭 socket 并 join 全部工作。
现有独立进程发送方使用同一所有者；新增真实回环并发、超限、超时和关闭回归。
详细边界与验收见 [12-invitation-sender-workers.md](../../12-invitation-sender-workers.md)。
2026-12-09 在 Sprite Linux x86_64 / Rust 1.99.1 修复原候选 Rustfmt 门禁，
新增真实 TCP 回环 3/3 及完整 PAKE 专项 50 项通过、0 失败、1 项原有子进程入口 ignored；
专项严格 Clippy、两套工具链专项格式检查及主项目格式检查通过，日志见候选契约。
随后 Sprite 完整工作区全特性 313 项通过、0 失败、3 项原有 opt-in ignored，
主项目严格 Clippy 及无默认特性检查通过；日志见候选契约。
[PR #28](https://github.com/bruceblink/sendmer/pull/28) 修正后常规 CI 48202373274 20/20、
PAKE CI 48202373272 4/4 通过，普通代码审查完成，已 Rebase 合并至
f9d580ced3ff7888e86b1276de9b65352bd65389，实测树与主线树一致。
合并后 CI 48203375984、48203375990 独立核验。
仍不宣称生产监听器、真实 RSS 上限或生产取消期限已经验证。

**E13.1-A 有界本地监听与可信路由切片（候选，2026-12-09）**：
复用 SenderOwner、Registry、Gate 与既有 SMI3，新增仅供隔离测试的 ListenerOwner。
可信本地入口预配固定 Context 和密钥，每个候选路由绑定独立 IPv4 回环端口；
所有端点共用一个 SenderOwner，不从网络数据选择或创建邀请。
候选端点上限 4；每次非阻塞轮询每端点最多 accept 一次，不建立待准入连接队列。
连接上限和 KSF 预算保持独立；已完成工作仅在 join 后回收槽位。
关闭顺序为停止所有监听端点、关闭 Registry、shutdown 受管连接并 join。
新增真实回环容量、突发连接、跨端点上下文绑定、并发 PAKE 与关闭回收回归。
契约见 [13-invitation-listener-routing.md](../../13-invitation-listener-routing.md)。
Sprite Linux x86_64 / Rust 1.99.1 实测新增监听器 4/4、完整 PAKE 54 项通过，
0 失败、1 项原有子进程入口 ignored；专项严格 Clippy、两套工具链专项格式检查、
代码规模门禁 129 文件与 5 项自测、邀请样本和指纹向量通过，日志 SHA-256 见契约。
本候选不重复计算基线根工作区实测。
[PR #29](https://github.com/bruceblink/sendmer/pull/29) 常规 CI 48204816314 20/20、
PAKE CI 48204816082 4/4 通过，普通代码审查完成，已 Rebase 合并至
82e321b58db0f5fc14d0fe93daa37328212cc28f，主线树与实测树一致。
合并后常规 CI 48206397366 20/20、PAKE CI 48206397358 4/4 均通过。
本切片不引入新线协议，不是生产发现或多路复用路由，不宣称内核 backlog、RSS、
网络洪泛、生产 Core 取消或真实用户确认已验收。

**E13.1-A 已授权真实 Core 会话取消联动切片（候选，2026-12-09）**：
在已合并的 ListenerOwner 与 SenderOwner 上接入可信本地取消测试配置。
实际发送者持有 SendHandle，独立进程接收者仅通过既有 SMI3 获得真实 Ticket。
在观察到实际部分传输后，分别验证接收方 watch 协作取消与发送方关闭所有者。
接收端本地截止时间改为请求协作取消并等待 Core 返回，不直接丢弃运行中的 receive future。
Legacy 与 TM1 四种组合均验证终态、无最终或暂存导出、缓存锁释放、实际持久存储重开、
非零已下载数据与未完成缺失范围；接收方取消后验证同一邀请不得再次交付。
原同进程试验因 Core 默认复用进程端点身份无法连接，改为独立接收进程，不修改生产身份语义。
Sprite Rust 1.99.1 新增两项测试、四场景通过，连续三轮复验 12/12 场景通过；
完整 PAKE 56 项通过、0 失败、1 项原有子进程入口 ignored；
严格专项 Clippy、两套工具链专项 Rustfmt、主项目格式、代码规模 130 文件及 5 项自测、
邀请样本与指纹向量均通过。证据见 [14-invitation-core-cancellation.md](../../14-invitation-core-cancellation.md)。
原候选常规 CI 48208776841 20/20 通过，PAKE CI 48208776805 为 3/4；
Windows sender-owner close 场景缺失终态证据，根因尚未确定。
已区分实际 Core 与 Evidence 错误，保留截止时间竞争中的真实终态并新增一致性拒绝回归。
修订后 Sprite 完整 PAKE 57 项通过、0 失败、1 项既有子进程入口 ignored，
专项严格 Clippy 与格式、代码规模及设计门禁通过，见候选契约第 5 节。
诊断修订常规 CI 48211547939 20/20 通过，PAKE CI 48211547897 为 3/4；
Windows 新证据确认发送方关闭场景的接收端实际 Completed，而非证据写入问题。
修订 Worker 独立 stop 信号、Core handle 资源任务和受管控制 I/O 有界取消检查，
取消不依赖阻塞 SMI3 读取返回，实际资源任务由 Share 唯一回收。
新增无 socket shutdown 的控制取消及无控制连接的真实 Core 取消回归 2/2，
真实 Legacy/TM1 四场景通过；Sprite 完整 PAKE 59 项通过、0 失败、1 项既有 ignored，
严格专项 Clippy、两套工具链格式、代码规模 131 文件与设计门禁通过。
具体证据与未证明边界见候选契约第 6 节。最终 head 常规 CI 48216263964 20/20、
PAKE CI 48216263882 4/4 通过；Windows 真实关闭场景均通过。
Sprite 精确代码树根工作区 313 项通过、根 Clippy 与无默认特性检查通过，
追加三轮真实取消复验 12/12 通过。[PR #30](https://github.com/bruceblink/sendmer/pull/30)
已审查并 Rebase 合并至 86bb5d729b16435fb24132b3e14d0221206a8854。
合并后 PAKE CI 48217597714 4/4 通过，常规 CI 48217597683 首次 19/20：
Windows MSVC Beta 缺失范围证据测试初始请求数 3 而非 2；已触发失败 Job 复跑，
原因尚未确定，不修改或绕过原恢复断言。后续合并需确认该基线门禁。
不修改生产协议、公开 API、生产依赖、原绝对截止时间、资源上限或现有取消断言。
未宣称生产取消硬时限、跨进程撤销 bearer Ticket 或生产监听器验收。

**E13.1-A 单邀请定向撤销与并发会话隔离切片（候选，2026-12-09）**：
复用可信固定路由、共享 Registry、Worker 独立 stop 与 Core 资源任务。
通过可信邀请 ID 定向撤销：先执行 Registry 撤销，再只停止该 ID 的受管工作；
保留有界路由墓碑，拒绝重入及重绑；未知 ID 无副作用，重复操作保留原结果，
已终态或 Registry 失败的已知路由仍停止对应工作但不伪报撤销成功。
工作槽与 KSF 许可不提前释放，正常 reap/join 负责回收。
两个独立接收进程的真实 Core 会话均达到部分进度后撤销一方，
另一方不收 stop，经本地观察屏障释放后完整导出；两种 Legacy/TM1 交叉组合通过。
Sprite Linux x86_64 / Rust 1.99.1 新增 4/4 测试、重复 4/4 通过，
完整 PAKE 63 项通过、0 失败、1 项原有忽略；严格 Clippy、
两套工具链专项 Rustfmt、主项目 Rustfmt、132 文件规模门禁及设计向量通过。
[15-invitation-targeted-revocation.md](../../15-invitation-targeted-revocation.md)
记录实际证据与边界。PR #30 合并后常规 CI 48217597683 复跑恢复 20/20。
[PR #31](https://github.com/bruceblink/sendmer/pull/31) 常规 CI 48219109542 20/20、
PAKE CI 48219109588 4/4 通过；四个原生专项 Job 均为 63 项通过；
Sprite 精确候选树完整根工作区 313 项通过，根 Clippy、无默认特性检查通过。
已审查并 Rebase 合并至 6d019536fc5f9a474f090c937a08db432c76ede2。
合并后 PAKE CI 48220295868 4/4，常规 CI 48220297399 的 Windows MSVC Nightly
过期测试首次超时，job 148022887641 复跑通过，工作流最终 20/20。
未确认底层过期超时及此前缺失范围异常根因，不放宽原断言。
不引入生产撤销通道、密钥分发或多路复用，不宣称撤回已经交付的 bearer Ticket。

**E13.1-A 已授权邀请终态结算切片（候选，2026-12-09）**：
在 PR #31 已验收并合并的主线继续开发。
Gate 持有已接受交付的结算义务；仅现有签名回执验证成功后，
通过 Registry.complete_delivery 复用 CoreOutcome::Completed 将原会话置为 Used。
后续本地 provider 清理失败不重新打开授权；失败或缺失回执保守消费交付，
不根据 EOF/控制异常推断远端可重试结果。未结算 Gate 释放时尝试失败结算，
Registry 原有所有者、generation、会话、过期与撤销检查保持权威。
重复/迟到回执不得重新授权；成功并发 Core 与撤销并发 Core 的 Registry 终态分别为 Used/Revoked。
Sprite 完整 PAKE 67 项通过、0 失败、1 项既有忽略；共享生命周期 26 项通过，
Rust 1.91.0 和 1.99.1 各自独立 -D warnings 生命周期测试 26/26；
根和 PAKE 严格 Clippy、两套工具链专项 Rustfmt、132 文件规模及设计门禁通过。
见 [16-invitation-terminal-settlement.md](../../16-invitation-terminal-settlement.md)。
保留既有同一会话 retry 状态模型；终态结算切片未开放真实控制适配器的 retry 转换。
[PR #32](https://github.com/bruceblink/sendmer/pull/32) 最终 head 常规 CI 48222523941 20/20、
PAKE CI 48222523363 4/4 通过；Sprite 精确候选树完整根工作区 313 项通过，
根 Clippy、无默认特性检查通过；普通审查完成，Rebase 合并至
9fafab2629d684234d3b79167d445551dfa71c79。
合并后常规 CI 48223747201 20/20、PAKE CI 48223747248 4/4 均通过。
本切片不改变生产协议、公开 API、依赖、资源限制或原有取消断言。

**E13.1-A 同一授权会话缓存恢复切片（候选，2026-12-09）**：
复用 PR #32 已验收主线、原 PAKE、原双方确认、原一次性 Ticket 交付、
原控制连接及发送 Share。可信本地测试接收者在观察真实部分进度后主动取消第一次 Core，
核验实际返回与合法 Cancelled 事件，重新打开未完成的持久缓存并释放检查 Store。
在同一接收进程、同一授权交互、同一借用 Ticket、同一精确配额及原有截止时间内，
至多启动一次第二 Core 接收。拒绝额外 PAKE 准入；两次 Core 事件各自独立会话 ID，
最终完整导出、缓存清理、唯一签名完成回执与 Registry Used 结算。
撤销场景在第一次 Core 已结算、第二次尚未启动时停止并 join 原发送工作；
关闭原控制连接使第二次调用被拒绝，部分缓存仍可打开。
本地观察屏障不是生产授权信号；无输入的 socket peek 不证明远端 Registry 活跃。
发送方仍保留原 Accepted(active=true) 义务至最终回执，不实现新的 sender-side retry 转换。
不声明实际线上缺失请求与已验证缓存范围完全一致、不声明所有撤销竞争均已解决。
Sprite 新增两项测试覆盖 Legacy/TM1 四场景，首轮及复验均通过；
完整 PAKE 69 项通过、0 失败、1 项既有忽略，严格 Clippy、两套工具链专项 Rustfmt、
134 文件代码规模及设计门禁通过。见 [17-invitation-same-session-cache-resume.md](../../17-invitation-same-session-cache-resume.md)。
[PR #33](https://github.com/bruceblink/sendmer/pull/33) 常规 CI 48225159870 20/20、
PAKE CI 48225159913 4/4 通过，Sprite 精确树追加完整根工作区 313 项通过，
根 Clippy、无默认特性检查通过，普通审查完成。
已 Rebase 合并至 3706c467b53f9e3395eb44c4042f8a01ea64ed42。
合并后常规 CI 48226271226 20/20、PAKE CI 48226271213 4/4 均通过。
不修改生产 Core、公开 API、依赖或资源限制。

**E13.1-A 签名恢复授权及撤销竞争切片（候选，2026-12-09）**：
在原 PAKE 控制连接上新增仅隔离原型使用的 ResumeRequest/ResumeGrant 固定 64 字节签名帧。
原邀请/attempt、双方身份、摘要、签名确认、原加密 Ticket 摘要及固定恢复序号绑定；
发送方签名另绑定原请求。发送方本地可信恢复模式选择该路径，不由网络选择。
Registry 在同一锁内核验原所有者、generation、Accepted(active=true)、过期、撤销，
每记录至多发放一次恢复许可，失败交付不返还许可。维持原活动交付结算义务，
不根据接收方声明推断远端 CoreOutcome，不开放再次 PAKE、第二次 Ticket 交付或生产 retry 接口。
接收者必须验证签名许可才启动第二次 Core，保留原接收预算与连接检查；
实际验证撤销先于许可、许可已验证但第二次调用尚未启动时的两种停止场景。
授权先于撤销的并发结果可以存在；不承诺撤回已交付 bearer Ticket、阻止已缓冲字节，
不宣称穷尽许可后实际传输中的取消/最终提交竞争。
Sprite 恢复相关测试 7/7、真实恢复复验 3/3（各含 Legacy/TM1），
完整 PAKE 74 项通过、0 失败、1 项既有忽略；共享生命周期 Cargo 28/28，
Rust 1.91.0 与 1.99.1 独立 -D warnings 各 28/28；
根及专项严格 Clippy、两套工具链专项 Rustfmt、135 文件规模和邀请设计门禁通过。
见 [18-invitation-signed-resume-grant.md](../../18-invitation-signed-resume-grant.md)。
新帧仅是未冻结隔离候选；不修改生产协议、Core、公开 API、依赖或配额。
原候选常规 CI 48228429593 20/20 通过，PAKE CI 48228429700 为 3/4；
macOS 恢复请求前撤销场景返回 Io 而非 Closed，具体系统错误码未记录。
修订在签名请求写入前检查已观察 EOF，保留签名许可及许可后边界检查，
新增真实 TCP 半关闭且零请求字节回归，未知 Io 不重新分类。
Sprite 恢复相关 8/8、完整 PAKE 75 项通过、0 失败、1 项原有忽略，
真实恢复复验 3/3、专项严格 Clippy、格式、135 文件规模与设计门禁通过；
证据见候选契约第 5 节。该修订 macOS 原三种真实恢复场景均通过，
但新增半关闭回归在对端关闭后设置 SO_RCVTIMEO 时返回 EINVAL（OS 22）。
仅将测试超时初始化移至关闭前，保持零请求字节断言；
最终 Sprite 恢复相关 8/8、完整 PAKE 75 项通过、严格专项 Clippy 与静态门禁通过。
前一精确修订根工作区 315 项通过、根 Clippy 与无默认特性检查通过。
见候选契约第 6 节；最终 head 常规 CI 48231578601 20/20、PAKE CI 48231578521 4/4，
macOS 75 项原生测试通过。Sprite 最终精确树完整根工作区 315 项通过，
根 Clippy 与无默认特性检查通过。普通审查完成，
[PR #34](https://github.com/bruceblink/sendmer/pull/34) Rebase 合并至
9bf7bcb689580ee94bed0440eb4eb55201daae90。
合并后常规 CI 48232655639 20/20、PAKE CI 48232655768 4/4 均通过。
未放宽原断言、超时或资源限制；原 Err(Io) 具体系统错误码仍未确定。

**E13.1-A 恢复运行期间撤销及导出后结算竞争切片（候选，2026-12-09）**：
原第二次 Core 调用期间增加独占控制连接的非阻塞检查 future，与 Core future、
原绝对截止时间共同 select。观察到控制异常后请求现有 watch 协作取消并等待实际 Core 返回；
不脱离 cleanup，不将 EOF 推断为 Core Cancelled，不把已完整导出伪造为取消。
保留实际合法 Core 终态；完成时验证字节及缓存清理后再次检查控制边界，
已撤销的原邀请不得通过迟到回执转入 Used。
新增 Legacy/TM1 第二次接收真实新增进度后撤销、实际完整导出后且回执前撤销场景；
前者核验合法 Cancelled 或可重试传输失败、未导出、持久缓存重开及新增已验证字节，
后者保留完整输出和已清理缓存，Registry 保持 Revoked。独立测试覆盖真实 socket EOF
触发协作取消、等待结算结果、完成和控制关闭同时就绪，以及 Registry 完成/撤销竞争。
Sprite 最终完整 PAKE 80 项通过、0 失败、1 项原有忽略，五项真实恢复回归复验 5/5，
共享生命周期 Cargo 29/29；Rust 1.91.0 和 1.99.1 独立 -D warnings 各 29/29；
根及专项严格 Clippy、两套工具链专项 Rustfmt、135 文件规模及设计门禁通过。
见 [19-invitation-running-resume-revocation.md](../../19-invitation-running-resume-revocation.md)。
仅隔离原型及共享测试；不改变生产 Core 或原子导出，不承诺文件系统提交内部竞争已穷尽，
不冻结生产协议或声明远端 Ticket 可撤回。
[PR #35](https://github.com/bruceblink/sendmer/pull/35) 常规 CI 48235952037 20/20、
PAKE CI 48235952128 4/4 通过；四个原生 PAKE Job 均通过 80 项。
普通审查完成，Rebase 合并至 40f4021d95d3ae569979bd98a6aca1428cd8a057，
合并后常规 CI 48239284332 20/20、PAKE CI 48239284279 4/4 均通过。
完整根工作区由当前候选 CI 验收，未重新执行 Sprite 完整根工作区。

**E13.1-A 生产适配器迁移评估与 KSF 实测切片（候选，2026-12-09）**：
基于 PR #35 通过的隔离原型，对照生产 Core 公开 API、准入、密码依赖及可信用户确认边界。
候选生产适配器采用独立、非默认包，继续消费 crate-root Core API；先做手工定位和单普通文件，
暂不把预固定双方公钥、固定口令、测试 bootstrap、Policy 自动 Allow 或观察文件移入生产。
确认实际 SendHandle 已提供 hash、size、entry_type、close/cancel、状态订阅；
一般目录精确文件数、准备阶段有序取消、单调有效期及双端真实身份建立仍须独立验收。
新增隔离手工资源探针及 Linux wait4 逐子进程采样工具；0/1/2 个认证工作各 5 次，
KSF 批次耗时中位数分别 0.003/169.831/191.847 ms，
峰值 RSS 中位数分别 16,632/77,628/143,304 KiB。
双工作预留 128 MiB 不等于进程 RSS 上限；不得据此冻结生产参数或忽略 Core、连接及清理预算。
根正常依赖图仍无 Argon2/pakery，测试专用确定性构造仅保留在独立测试包。
完整 PAKE 80 项通过、0 失败、2 项忽略（新增手工资源采样入口，原有子进程入口）；
严格专项 Clippy、格式、137 文件规模及设计门禁通过。
详见 [20-invitation-adapter-transition.md](../../20-invitation-adapter-transition.md) 和
[原始资源采样](../../evidence/2026-12-09-invitation-ksf-linux-x86_64.json)。
[PR #36](https://github.com/bruceblink/sendmer/pull/36) 常规 CI 48241124771 20/20、
PAKE CI 48241125022 4/4 通过；普通审查完成，Rebase 合并至
24e34a0bf32ce1abfa056cbbd2e8f1f4c717606e。合并后常规 CI 48244021459 20/20，
PAKE CI 48244021525 首轮和复跑均为 3/4：macOS 两处重放检查单次 poll 返回空结果。
主线该门禁仍为红色；不能将单次非阻塞 accept 未就绪冒称实际接受或拒绝。
生产迁移前需确认密码参数、真实 offer/身份绑定、随机源失败、独立资源预算、绝对期限与清理；
不新增根生产依赖、公开 API 或默认功能。
