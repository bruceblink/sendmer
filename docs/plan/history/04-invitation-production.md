# 生产邀请、真实交付与签名恢复历史

> 历史快照，仅供追溯，不是当前执行指令。
> 来源：main 4e945767595e5347fd8662012b8b8abaefeff946 的 docs/MAINLINE.md 第 875–1170 行。
> [当前主线索引](../../MAINLINE.md) · [历史索引](../90-history-index.md)

---


**E13.1-A1 独立密码协商与邀请 bootstrap 候选（候选，2026-12-09）**：
新增独立 publish=false 包 adapters/invitation（sendmer-invitation），
不作为根 crate 默认或可选依赖；从原隔离测试提取现有 Context、KSF、角色化 SPAKE2、
密钥确认、AEAD、签名证明，旧原型直接调用同一实现，固定 RFC 向量仍留在测试包。
复用依赖库 ChaCha20 CSPRNG，以可失败 OS entropy 生成种子；取消真实协商的 UnwrapErr，
通过私有失败注入测试发布、接收尝试、PAKE share 生成和 AEAD nonce 路径。
新增未冻结 91 字节公开 offer 和 80 字节 attempt hello，UUIDv4、完整指纹外部 pin、
原发布记录摘要绑定及双方公钥持有证明；实际生成身份并完成真实 PAKE。
固定原 171 字节 Context、v1 指纹向量、原 proof purpose、密钥派生和一次性载荷语义。
共享单一 KSF 预留常量，根默认及最小依赖图无候选密码依赖，独立正常图无 test-utils；
根打包清单仍包含共享常量且不包含独立适配器包。原有四 Job 专项 CI 增加独立库
正常构建、feature graph、测试及 Clippy 门禁。
并修复 PR #36 合并后两处 macOS 重放观察竞态：复用统一有界同连接轮询，
拒绝断言及原期限不变。旧主线 PAKE CI 仍红，须以本修订的准确 head 完整 CI、
特别是 macOS 原生成功修复证据，以及普通审查作为合并门禁，不反复复跑旧代码。
Sprite 独立库 Rust 1.91.0/1.99.1 各 8/8 与严格 Clippy 通过，
完整 PAKE 80 项通过、0 失败、2 项既有忽略，根生命周期 29/29，
Rust 1.91 独立生命周期 29/29，根/专项严格 Clippy、格式、144 文件规模、
设计门禁和 KSF 手工采样烟测 3/3 通过。
详见 [21-invitation-bootstrap-candidate.md](../../21-invitation-bootstrap-candidate.md)。
[PR #37](https://github.com/bruceblink/sendmer/pull/37) 常规 CI 48248893540 20/20、
扩展 PAKE CI 48248893637 4/4 通过；macOS 原两处重放观察回归均通过。
普通审查完成，Rebase 合并至 0627d42dabb30a950f8cf831aa38aafd94eaa962；
合并后常规 CI 48251790231 20/20、PAKE CI 48251790220 4/4 均通过。
本切片不是生产协议冻结或完整 A1 结束；根生产源码、Cargo.toml/Cargo.lock、
现有直接 Ticket 路径及配额不变。

**E13.1-A1 固定词表、六词生成与规范化切片（候选，2026-12-09）**：
引入 EFF 2016 年原始 Large Wordlist 数据，固定 7,776 个唯一词及 SHA-256，
保留四个原带连字符词和作者/来源/许可说明；Windows checkout 保持原始字节。
以现有可失败 OS 随机源独立有放回抽取六词，u16 拒绝采样仅接受 0..62208，
每词恰好对应八个接受值，单词最多 128 次随机抽取，失败不返回部分口令。
规范化 v1：最大 256 字节，仅 ASCII 字母、空格、连字符；统一小写，
空格为明确边界，连字符可为词内字符或分隔符，要求唯一六词字典解释，
规范化为单空格连接的六个原词；拒绝歧义、非法字词、控制字符及非 ASCII。
ShortCode 无 Debug/Display/Clone/序列化，使用 Zeroizing 存储，
仅显式本地 expose；真实 bootstrap 两端 typed start_pake 复用原 KSF 与 PAKE。
未冻结 offer schema 2 固定 128 字节，原 91 字节字段后追加词表版本 u16、
规范化版本 u16、词数 u8 和 32 字节原文件 digest；拒绝旧长度/未知 profile。
现有 171 字节 Context 通过完整 offer digest 绑定这些字段，原 v1 指纹、hello、
KSF 参数、原低层测试向量及一次性交付不变，不开放生产端口。
Sprite 独立库 Rust 1.91.0/1.99.1 各 14/14、两套严格 Clippy 通过；
完整 PAKE 80 项通过、0 失败、2 项既有忽略，专项严格 Clippy、格式、
146 文件规模及设计门禁通过；独立正常依赖图仍无 test-utils，根发行范围不变。
详见 [22-invitation-short-code.md](../../22-invitation-short-code.md)。
[PR #38](https://github.com/bruceblink/sendmer/pull/38) 常规 CI 48254717292 20/20、
PAKE CI 48254717320 4/4 通过；普通审查完成，Rebase 合并至
fdffa3884a7af904485ee25150340dd91d114ab4，合并后常规 CI 48258750274 20/20、
PAKE CI 48258750335 4/4 均通过。A1 尚未完成生产参数确认。

**E13.1-A2 本地发布所有者、单调期限与认证准入切片（候选，2026-12-09）**：
将原 tests/support/invitation_lifecycle 的唯一状态机与 Registry 迁至
shared/invitation/lifecycle，由根集成测试、原 PAKE 原型、独立库共享同一源码。
正常独立库仅开放 typed publication/admission/authentication 所有者；
旧确认、一次性交付、回执、retry 转换保留在同源码的测试范围，不开放生产调用。
每个可信 AdmissionOwner 共享原 64 记录、4 worker、128 MiB KSF 预留（实际 2 槽）、
20 次全局滚动准入和每邀请 5 次/60 秒、20 次认证失败撤销规则；非进程全局硬 RSS 门禁。
可信本地发布创建随机 offer 和六词；墙钟只用于原 offer 期限展示及接收侧 preflight，
Registry 以生成开始时的单调绝对期限为权威，在锁内采样实际时钟，
不因生成、等待锁、迟到登记或时钟回退延长期限。
Publication 绑定原 Registry/ID/generation；旧 token 不能准入或撤销替换记录。
发送端验证严格 hello、原 offer digest、接收者 share 签名后申请许可，
实际 KSF、PAKE MAC 及原 Ready 签名校验持有同一唯一许可；每个边界检查原期限。
认证成功才释放许可并生成不暴露应用密钥/交付能力的 Authenticated；
放弃、错误和过期走原失败结算，已认证未授权会话释放时保守撤销。
撤销/关闭不提前释放活动许可，不是 worker join 或已交付 Ticket recall。
Sprite 两套 Rust 工具链独立库 51/51（含共享契约 32 项），根生命周期 32/32、
完整 PAKE 83 项通过、0 失败、2 项原有忽略；根/独立库/专项严格 Clippy、
根无默认特性检查、格式、149 文件规模及设计门禁通过。
详见 [23-invitation-monotonic-admission.md](../../23-invitation-monotonic-admission.md)。
[PR #39](https://github.com/bruceblink/sendmer/pull/39) 常规 CI 48264008401 20/20、
PAKE CI 48264008541 4/4 通过，普通审查完成，Rebase 合并至
9be4ece01aef411e037380f8aa098591b756d1ef；
Sprite 同树补充完整根工作区 319 项通过、0 失败、3 项既有忽略；
合并后常规 CI 48265645553 20/20、PAKE CI 48265645448 4/4 均通过。

**E13.1-A2 可信本地决策与一次性授权预留切片（候选，2026-12-09）**：
独立库增加接收者消耗式认证状态与本地单调期限检查，保存实际双方 share/MAC transcript；
共享原 purpose 4/5 签名编码及固定 65 字节决策帧，原 PAKE 原型直接复用。
发送端 Authenticated 仅接受可信本地准备的固定 50 字节单文件摘要，
用既有一次性 summary key 加密；接收端严格解密解析、根类型/文件数和本地字节上限检查。
双方明确本地回调接收已绑定邀请/attempt、对端临时指纹与相同摘要；
发送端先决策，接收端须验证原发送者允许签名后才调用本地决策，
拒绝或迟到/错误签名不会进入授权。Registry 确认/接受与失败结算复用原唯一状态机；
回调和密码运算不持 Registry 锁，决策后重新检查权威期限和撤销。
仅生成不可克隆 Authorized 预留及接收端本地 ReceiverAuthorized，
没有生产 Ticket 读取、加密交付、解密或 Core 访问；放弃未履行的预留消费为 Used，
已撤销/过期记录不被复活。待绑定实际 SendHandle 和快照摘要才开放交付。
Sprite 两套工具链独立库各 60 项通过（含共享生命周期 32 项）、根生命周期 32/32、
完整 PAKE 83 项通过、0 失败、2 项原有忽略；根/独立库/专项严格 Clippy、
无默认特性、格式、151 文件规模及设计门禁通过。日志见
[24-invitation-local-consent.md](../../24-invitation-local-consent.md)。
[PR #40](https://github.com/bruceblink/sendmer/pull/40) 常规 CI 48269497138 20/20、
PAKE CI 48269496880 4/4 通过，普通审查完成，Rebase 合并至
ee877a61cbbf95b662eb6e3dd10456a916b5c2c3；合并后常规 CI 48272457259 20/20、
PAKE CI 48272457028 4/4 均通过。可信 UI 实际人机操作、Core 准备与交付绑定仍未验收。

**E13.1-A2 v0.14.0 手工地址 TCP 控制与资源所有权切片（候选，2026-12-09）**：
新增独立库 control 模块，显式本地 bind/手工 SocketAddr connect，使用外部可信完整 pin；
实际 offer、hello、share、MAC、Ready、加密摘要和双方签名决策在原 TCP 连接完成。
固定 9 字节帧头及固定长度正文，先验证类型、顺序、长度，不按网络长度分配。
单服务 ControlOwner 共享最多 4 个活动连接（含出站 connect）及 128 MiB KSF 预留
（64 MiB/工作，最多 2 个发送/接收合计许可），原 sender Registry 准入/限流不变。
非阻塞 accept 前持连接许可，实际 socket 和许可共同持有至释放；
5 秒连接期限、30 秒认证阶段期限、原邀请绝对期限，部分 I/O 不续期。
关闭及撤销为协作停止，活动 I/O 在下一检查边界退出，实际工作持有许可至结束；
不声称能抢占 KSF/可信宿主回调或自动 join 外部工作。
认证后保持同一连接及原状态；双方确认只生成原一次性授权预留，
不开放实际 Ticket 或 Core。详见 [25-invitation-tcp-control.md](../../25-invitation-tcp-control.md)。
Sprite 两套工具链独立库各 71/71（新增 11 项真实 TCP/资源回归），
旧完整 PAKE 83 项通过、0 失败、2 项既有忽略，严格 Clippy、Rustfmt、
155 文件规模及设计门禁通过。本切片仍需准确 head 跨平台 CI 与普通审查；
PR #41 原 head 495a16fc45ffb2535b103057f6f89165839820ad 的 PAKE CI
48277038515 已通过；常规 CI 48277038847 在本切片开始时尚未结束。
按用户新的连续推送要求，在同一未合并 PR 上追加独立 Core 准备提交，
不等待旧 head CI；只有最新准确 head 的 CI 与普通审查通过后才合并。

**E13.1-A2 v0.14.0 Core 准备资源所有权及真实摘要绑定切片（候选，2026-12-09）**：
独立适配器增加非默认 core-transfer 特性，消费 crate-root SendHandle API；
根 Cargo 依赖与锁文件不变。Core 新增实际导入普通文件数访问器，
TM1 在 router 启动前核对实际 manifest 根类型与准备阶段类型，拒绝不一致。
受控 prepare_file 仅接受可信本地单普通文件、显式非零字节与导入预算；
限制一个 payload file、一个接收者、TM1，禁止 ready-relative 第二期限。
每服务最多一个准备/活动/待清理 Core share，许可覆盖唯一工作线程、Core future、
实际 SendHandle、取消和 join；超时/撤销/断连不直接丢弃准备 future，
晚到 handle 必须实际 cancel，活动 share 监测原绝对期限、定向撤销及 owner.close。
通过真实 handle 的 hash、size、entry_type 和 file_count 生成摘要，
PreparedSender 与 PreparedReservation 消耗式持有原 worker/原控制连接/原授权。
不返回裸 handle 或 Ticket，不声称 stop 能抢占 Core 或任意可信回调，
也不声称 Core 的现有尽力删除语义变为硬磁盘回收保证。
Sprite Core 定向回归 9/9、独立库 Core 组合 76/76 通过；
lint-only 修订后根及独立默认/组合严格 Clippy、格式、157 文件规模、设计和 actionlint 通过。
详见 [26-invitation-core-preparation.md](../../26-invitation-core-preparation.md)。
本轮不等待远端 CI，仍须最新 head 原生 CI 与普通审查；
PR #41 第二个 head 1bc6b903773b29c9e417fc9f76742c8075a42c13 的扩展 PAKE CI
48281992528 已通过；常规 CI 48281992460 在下一切片开始时仍在执行。
继续在同一候选分支提交，不等待旧 CI，不放宽最新 head 合并条件。

**E13.1-A3 v0.14.0 一次性交付、实际单文件接收与签名回执切片（候选，2026-12-09）**：
仅原 PreparedReservation 可请求唯一 Core worker 序列化同一实际 SendHandle 的 Ticket，
消耗原 PAKE 应用密钥并在原 TCP 连接发送一次加密 envelope；不暴露裸 Ticket，
不接受宿主任意拼接的 Ticket，不提供第二次发放。帧种类 6 使用有界长度，
解析头部后才分配最多 4124 字节；种类 10 为固定 64 字节回执。
Core 新增 receive_expected_file 及 ReceiveFileExpectation，先校验批准的根 hash/HashSeq，
在下载载荷前强制 TM1 有界认证元数据分类，核对实际单普通文件、恰好批准字节数
（包括零字节），并在原子导出前对已缓存/下载 manifest 再验证。
接收端共享每服务一个 Core 操作许可，监测原控制连接和期限，停止时请求 watch
取消并等待实际 Core 结算。只有真实成功返回才签回执，绑定原 Context、
摘要、双方签名决策和原 envelope SHA-256；发送方验证后消费原授权，再关闭并 join
同一 provider。缺失/伪造回执消费而非重新授权；已成功导出的结果与回执状态分开返回，
不删除已提交输出、不伪造取消。仍未接入新路径的签名恢复许可或正式 CLI。
详见 [27-invitation-file-delivery.md](../../27-invitation-file-delivery.md)。
Sprite 最终组合 80 项通过、0 失败、1 项子进程专用忽略入口，默认独立库 71/71；
真实独立进程正常/空文件、错根/错大小、伪造/未送达回执及超长 envelope 回归通过。
根/独立库严格 Clippy、根无默认特性、格式、160 文件规模及设计门禁通过。
最新 head 完整常规及扩展原生 CI 仍需验收。本轮推送后不等待远端 CI；
下一步收敛新路径恢复许可与实际 CLI/发行集成，遵守第 0 节 v0.14.0 发行范围。

**E13.1-A4 v0.14.0 独立交互式 CLI 候选切片（候选，2026-12-09）**：
新增独立 cli-candidate 特性与 sendmer-invitation-candidate 二进制，
保留 Core 单向组合；根包、现有 CLI 和发行工作流不变。显式地址、完整可信 pin、
非零资源限额、绝对有效期、双方本地确认与原实际单文件交付闭环。
仅接受真实终端；六词隐藏输入、有界输入窗口、拒绝旧预输入、无自动批准、
不打印裸 Ticket 或底层错误。外部中断请求关闭并等待原工作结算；
真实输出提交与签名回执状态独立，固定退出码不伪造终态。
详见 [28-invitation-terminal-candidate.md](../../28-invitation-terminal-candidate.md)。
Sprite 严格 Clippy、3 项候选单元及 2 项进程测试、真实 POSIX 双终端烟测全部通过；
Rust 1.91 锁文件解析通过，完整 MSRV/原生 CI 与真实 Windows 控制台交互仍待验收。
仍为独立候选，不声称已进入正式 sendmer CLI 或发行资产；
下一步收敛正式单包集成与新路径签名恢复授权，保持第 0 节发行边界。

**E13.1-A5 v0.14.0 共享邀请实现与正式打包接缝（候选，2026-12-09）**：
将邀请适配器权威源码、终端交互和 EFF 词表/许可声明迁入 shared/invitation，
独立适配器保留原 crate API facade 和候选二进制入口，复用同一实现而非复制代码。
根发行包纳入共享源码及原词表；CI 核对所有已跟踪共享邀请文件均包含于 Cargo 包。
迁移不改变根依赖、CLI、Core API、协议帧、授权/配额/回执或发行版本。
修复独立接收子进程硬编码测试名随模块迁移失效的问题，使用当前模块路径派生测试名；
不延长超时，不放宽真实交付和配额断言。
当前切片只建立无反向 Cargo 依赖的源码接缝；下一切片新增根包可选邀请特性、
真实 sendmer CLI 分发及正式发行资产验收，避免公开未冻结的内部密码学 API。
详见 [29-invitation-source-sharing.md](../../29-invitation-source-sharing.md)。
本地完整组合库 80 项、CLI 5 项、真实双终端及根生命周期 32 项通过；
33 个共享文件打包清单完整。默认特性单独复验与最终 Clippy 因本地 I/O 等待未完成；
最新准确 head 的完整 CI 必须重新通过。上一 head 普通 CI 存在 Windows MSVC 恢复范围计数失败。

**E13.1-A6 v0.14.0 根包正式 CLI 集成切片（候选，2026-12-09）**：
根 sendmer 二进制通过可选 invitation 特性直接编译 shared/invitation 的同一实现，
不依赖独立适配器包，不公开新的 crate-root 密码学 API，不形成 Cargo 循环。
正式命令为 sendmer invite send 与 sendmer invite receive；在旧 CLI Tokio runtime、
更新检查及 tracing 初始化之前分发。保留公开 Args/Commands 类型及旧 send/receive/recv/cache
路径；未开启 invitation 时安全拒绝该命令。根默认 cli 与无默认特性保持不变，
正式 all-features 发行构建包含邀请能力；Cargo 安装已有 --all-features 路径不变。
独立 core-transfer 原特性名保留为兼容别名。共享终端实现、输入、退出码、
真实 Core 交付、回执及已有恢复安全语义不变。
根锁文件仅引入必要的已验证候选依赖，ctutils 因 crypto-bigint 要求由 0.4.3 升至 0.4.9；
回退其他无关版本升级。发行质量门禁改为 all-features Cargo package 验证，
原生 CI 验证正式二进制帮助与真实 POSIX 双终端交付；
词表署名保留在帮助及 BUILD-METADATA.txt 的新增键中，不改变两成员归档契约。
详见 [30-invitation-root-cli.md](../../30-invitation-root-cli.md)。
Sprite 根二进制 97 项、进程 4 项、真实 sendmer invite 双终端及严格 Clippy 通过；
实际 .crate 212 文件及包内 Rust 1.91 metadata 通过；根默认/最小实际复验和包内编译仍待完成。
新路径签名恢复授权、生产参数审查、完整原生跨平台及发行演练继续开放；
不冻结协议、更新正式版本或创建 Tag/Release。

**E13.1-A7.1 v0.14.0 正式适配器一次性签名恢复许可（候选，2026-12-10）**：
复用原候选 kind 11/12 固定 64 字节 Request/Grant 与 purpose 7/8，
绑定原 Context、摘要、双方确认、Envelope digest、恢复序号 1 及原 Request。
原 deliver() 仅接受 Receipt；明确受信本地选择 deliver_with_resume() 才允许一次请求，
在原 Registry 锁内消费许可、同一 Worker/Share/Ticket/连接/期限，
发放前后检查实际生存状态；Grant 后只允许原签名 Receipt。拒绝伪造、跨邀请、
重放、撤销、过期及未启用策略，不返还许可或产生第二次 Ticket。
接收端 Request/Grant 仅 cfg(test)；正式 CLI 行为不变，未接入第二次 Core。
A7.2 必须实现实际失败及持久缓存资格、同一 Ticket 第二次 checked Core 与撤销竞争验收，
之后才开放正式 CLI 本地恢复选择。另补 Windows 间歇恢复范围计数的脱敏诊断，
保留严格请求计数及精确缺失范围断言，未证明根因或修复。
详见 [31-invitation-resume-grant.md](../../31-invitation-resume-grant.md)。
Sprite 生命周期 32 项及静态门禁通过；本地编译器因文件系统 I/O 阻塞中止，
新增签名/真实控制及范围诊断尚未完整验收，当前仅为待 CI 候选。

**E13.1-A7.2 v0.14.0 接收端严格恢复资格与第二次 checked Core（候选，2026-12-10）**：
新增仅 manifest+persistent-recovery 的隐藏文档 Core evidence 接口；
第一实际 checked Core 仅接受已分类的 retryable Transferring Timeout/Failed，
拒绝取消、其他阶段及通用传输错误，不借旧重试分类绕过配额/存储错误。
原独占 lease 下实际 LocalInfo、严格 endpoint/store/cache 结算、重开后
同一真实非空未完整 missing、第二独占 lease 下再次完全一致才可恢复。
证据不可 Clone，绑定原设置/摘要及 Ticket 文本 digest，不依赖 advisory snapshot。
适配器明确 opt-in receive_file_with_resume；第一成功直接 Receipt，
失败证据及原 Request/Grant 验证后消费一次 token，第二次实际 checked Core，
继续同一 Wire/Share lease/Ticket/summary/绝对期限，监测撤销并等待真实结算。
原 CLI、直接 Ticket、默认 receive/deliver 不变；新增真实 provider 缺失范围、
缓存变化和 opt-in 一次成功回归。完整 signed grant + 两次实际 Core 及
运行中撤销/提交竞争专项仍待验收，不开启正式 CLI 恢复参数或冻结协议。
详见 [32-invitation-recovery-evidence.md](../../32-invitation-recovery-evidence.md)。
Sprite 生命周期 32 项、171 文件及静态门禁通过；Cargo 文件系统 I/O 阻塞，
新增 Core/适配器编译、Clippy 及真实恢复测试均待最新 CI 验收。

**E13.1-A7.3 v0.14.0 签名恢复端到端及撤销竞争（候选，2026-12-10）**：
A7.2 上一准确 head 的 PAKE 及十五个跨平台测试 job 均通过；普通 CI 唯一失败为
Rust 1.100 Clippy 两处 MutexGuard significant_drop_tightening，已独立修复并推送。
新增根二进制 test-only 真实 iroh provider throttle fixture 与独立接收子进程，
复用正式适配器 PAKE/双方批准/加密 Ticket/一次性 Grant/Receipt 及 A7.2
实际 Core evidence 两次调用。生产发送 exchange 保留原 Worker.issue_ticket、
原生存检查、回执后持有 Wire 直到真实 Worker 结算的顺序；
test-only provider 入口不进入正式 CLI 或库，不替代生产 Worker。
四场景：真实超时后 exact missing 成功恢复、Grant 前撤销、第二 data GET
实际运行中撤销、Completed 导出后 Receipt 前撤销。保留严格真实请求计数、
实际缓存重开、不同 Core session、原 Registry 终态和输出不可回滚语义。
详见 [33-invitation-resume-end-to-end.md](../../33-invitation-resume-end-to-end.md)。
Sprite 格式/172 文件/协议向量静态检查通过；Cargo 缓存 I/O 阻塞，
新增四项实际运行及严格 Clippy 待最新 CI。仍需 Grant 后第二调用前竞争、
生产 Worker 故障与 join 专项及正式 CLI 参数；不提前冻结协议或发布。

**E13.1-A7.4 v0.14.0 已验证 Grant 后、第二次接收前的撤销边界（候选，2026-12-10）**：
A7.3 私有 import E0603 已独立修复；修复 head 8b216b15b585f4adcb9727fdbd9ab7557bf6b4d8
的 PAKE 四项、Rust 1.91、lint 及 Linux GNU stable 实际五项 Core/四项签名恢复回归通过；
普通 CI 当时 17/20 成功，未标全矩阵通过。
新增真实已验证 Grant 后测试屏障、撤销并等待原连接及 provider 关闭，
确认第二 Core 从未开始、仅一次 data GET、保留部分缓存、无输出及 Registry Revoked。
生产入口固定 no-op，保留签名后的原 wire.boundary；五场景均核验 Started 计数。
拆分独立 provider 测试模块，保持 600/120 规模门禁。详见
[34-invitation-verified-grant-boundary.md](../../34-invitation-verified-grant-boundary.md)。
本地 173 文件/格式/向量静态门禁通过；直接编译仍受 Sprite 依赖读取 I/O 阻塞，
本次新增场景待最新 CI。下一切片为生产 Worker 真实恢复及资源结算验收，
之后才开放正式 CLI 恢复选项。不提前冻结协议、合并或发布。

**E13.1-A7.5 v0.14.0 生产发送 Worker 真实暂停、恢复与结算（候选，2026-12-10）**：
A7.4 provider 子模块缺少 SocketAddr 导入已单独修复；准确 head
e2e4252e6678313bf549343e804ad1309c00278b 的普通 CI 20/20、PAKE CI 4/4、
Rust 1.91、严格 Clippy 及五项真实签名恢复/撤销测试全部通过。
新增 Unix 专用真实生产 Worker 双进程 fixture，使用原 prepare_file、deliver_with_resume、
receive_file_with_resume 与真实限速，在实际传输进度后暂停本次测试 sender，
观察真实传输 Timeout 后恢复原进程以完成清理、实际 cache reopen、签名 Grant
和第二次 checked Core。要求实际文件一致、两个接收 session、原签名 Receipt、
一次发送 session、原 Registry Used、真实 join 前后资源租约计数及 sender 临时目录清理。
仅 test-only 观察计数，不替换 provider、Ticket 或生产错误，不开放新 CLI 参数。
详见 [35-invitation-production-worker-resume.md](../../35-invitation-production-worker-resume.md)。
本地 174 文件/格式/协议向量静态检查通过，Cargo 文件系统 I/O 阻塞；
新增 Worker 测试待实际 CI，Windows 对应故障注入及生产 Worker 定向撤销专项仍开放。
保持原 PR 候选边界，后续再完成正式 CLI、安全及发行验收。

**E13.1-A7.6 v0.14.0 生产 Worker 定向撤销与资源结算（候选，2026-12-10）**：
A7.5 准确 head 30c9c8420b0cd7010441cfa6be345bbd1c6b651b 的
普通 CI 20/20、PAKE CI 4/4、Linux/macOS 真实生产 Worker 超时恢复与 join 通过。
审查发现撤销先发 stop flag 再更新 Registry 存在 Authorized drop 先消费的竞争窗口；
改为先执行 Registry 终态，再发布 stop。迟到 Used 不发送停止信号；
其他错误保守停止，新增真实认证连接和消费后迟到撤销测试。
新增生产 Worker RevokeRunning 双进程场景，实际第二次 Core 进度超过
第一次重开已验证字节至少 256 KiB 后定向撤销原 publication，不关闭 owner；
验证原连接释放、Core Cancelled 后尚未 join 仍持有 share、真实 join 后全部归零，
两个接收 session、无输出/成功回执、实际缓存增量及原 Registry Revoked。
保持 A7.5 正常恢复场景及生产配额、期限、重试默认值；不开放正式 CLI 恢复开关。
详见 [36-invitation-production-worker-revocation.md](../../36-invitation-production-worker-revocation.md)。
本地格式/174 文件/协议向量通过；此前新增 fixture 的 Cargo 验证 I/O 超时退出 124，
本次修复及新测试待最新完整 CI。Windows 生产 Worker 故障注入证据仍开放，
后续推进正式 CLI 显式恢复选项、安全审查与发行验收，不提前发布。
