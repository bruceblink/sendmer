# E13.1-A 生产邀请适配器迁移评估与 KSF 资源实测

状态：PR #36 隔离评估已完成合并前验收并 Rebase 合并；合并后 macOS 重放检查存在待修复阻塞。
不是生产协议冻结、正式适配器发布或 E13.1 最终验收。
基线：PR #35 合并后的 main 40f4021d95d3ae569979bd98a6aca1428cd8a057。
合并前常规 CI 48235952037 20/20、PAKE CI 48235952128 4/4；
合并后常规 CI 48239284332 20/20、PAKE CI 48239284279 4/4。

## 1. 迁移决定及范围

继续将 sendmer Core 与邀请控制面分离。候选生产实现采用仓库中的独立非默认
sendmer-invitation 适配器包；本切片不创建或发布该包。
默认 sendmer 构建、现有直接 Ticket/QR 入口及现有用户保持不变。
独立客户端负责真实 UI 和用户选择，不将 UI 验收纳入 Core 的默认测试。
优先验证手工定位、单普通文件、单进程所有者、至多一个实际 provider share 的最小切片。
上述单文件及单 share 为保守的迁移范围提案，不是生产默认资源参数冻结。
暂不实现自动发现、远端 rendezvous、目录通用摘要、跨进程 Ticket 持久化、多路复用、
后台移动传输或 CLI 发布。短口令本身不提供网络定位。

依据 [01-invitation-confirmation-design.md](01-invitation-confirmation-design.md)、
[07-invitation-pake-prototype.md](07-invitation-pake-prototype.md) 至
[19-invitation-running-resume-revocation.md](19-invitation-running-resume-revocation.md)
的当前可执行证据；保留此前威胁模型、保守恢复及一次性交付规则。
所有密码学和资源参数仍须普通设计/代码审查确认。隔离原型通过不等于生产安全证明。

## 2. Core 接口复核及待补齐边界

实际源码：src/lib.rs、src/core/options.rs、src/core/results.rs、
src/core/receiver/entry.rs、src/core/receiver/cleanup.rs、src/core/transport/identity.rs。

- 发送准备：send_handle_with_events 返回不透明 SendHandle。
  已公开 hash、size、entry_type、ticket、transfer_status、状态订阅及消耗式 close/cancel。
  适配器从可信本地文件选择和受限 SendOptions 开始，不能由对端选择路径或预算。
  先取得独立准备资源许可，再创建实际 provider；只有准备成功且实际摘要经过校验，
  才允许进入确认与交付。未经过双方确认不能读取并发送 Ticket。
- 摘要：现有 SendHandle 能核验实际根 hash、字节数和根类型，单文件可使用固定文件数 1。
  未提供任意目录的实际导入文件计数。不能把对可变源目录的独立遍历冒充
  已导入快照摘要。未来目录支持需要由真实导入快照生成的可审查摘要接口；
  若必须新增 Core API，先独立评审兼容、示例、迁移及下游适配。
- 接收：receive_with_limits_and_cancellation 接收既有 Ticket、ReceiveOptions、
  ReceiveLimits、结构化事件和 watch 取消；已验收 TM1 用户文件/载荷精确配额。
  生产适配器以可信本地上限和已经核验的摘要共同约束接收，不扩大既有配额。
  输出目录、缓存目录和缓存策略由本地所有者决定；不得由网络覆盖。
- 准备阶段停止：现有 SendHandle 的 cancel 仅在 handle 已就绪后可用。
  原型 Share::start 使用 timeout 包装准备 future，不能直接作为生产取消所有权证据。
  必须保留准备任务及许可，明确停止请求与实际任务结算；过期后若返回 handle，
  立即关闭或取消并等待实际回收。不得仅因 timeout 或停止请求提前释放许可。
  若现有 API 无法提供可靠准备取消，另立 Core 接缝修订，不复制内部 Router/Store。
- 有效期：SendOptions.session_lifetime 从发送端 ready 后计时，并非邀请发布时的
  单调绝对截止时间；适配器必须保留原绝对期限，准备后重新检查剩余预算，
  到期停止独立所有者。网络墙钟字段只用于展示和协议绑定，不作为最终授权时钟。
- 最终提交：PR #35 验证真实导出完成与回执结算之间的撤销边界，不证明文件系统
  rename 内部的所有竞争。保留实际完成输出与实际 Core 终态；发送方 Registry
  的完成/撤销独立线性化。不能删除已提交输出、伪造 Cancelled 或保证远端 Ticket 可撤回。
- 身份及分享：现有默认 Core 端点身份为进程级策略，不能将独立分享等同独立身份。
  SendOptions.max_receivers 是连接容量，不等于 PAKE 对端身份授权。
  Ticket 是 bearer capability；复制后的能力与已缓冲字节不受回执签名撤回。
  多 share 路由及隔离需要实际证据，不能从隔离回环 listener 推断生产结论。

## 3. 生产信任引导与密码依赖门禁

原型通过私有 stdin 注入预固定 Context 和双方合成临时公钥；SenderJob 使用
固定 fixture 口令、Policy、路径和测试配置。真实客户端没有这套预置信任。
生产候选必须先评审有限长公开 offer、严格解析及规范化向量，
绑定可信本地发布记录、邀请 ID、suite/版本、有效期、真实 sender 公钥及 offer digest。
receiver 的临时公钥和尝试 ID 必须新鲜且在 PAKE 和原上下文中绑定；
网络提供的 receiver key/持有证明不是预先信任，也不是用户同意。
在密码学确认后向双方展示已绑定的身份指纹及实际摘要，使用与原 session/generation
绑定的明确本地同意或拒绝。禁止网络输入产生 Allow、登记邀请、选择文件或更改资源预算。
拒绝、过期、身份不匹配及应用关闭均走原保守终态。正式 offer 编码、尝试分配规则、
短口令词表及规范化仍待独立设计与固定向量；本评估不定义新的生产线协议。

当前密码原型固定 pakery 0.6.2、P-256 SPAKE2、Argon2id v19
（64 MiB、3 次迭代、1 lane、64 字节输出），独立包使用 test-utils 做标准向量。
源代码中的 rand_core::UnwrapErr(getrandom::SysRng) 将随机源失败转换为 panic；
根发行配置 panic=abort，因此不能把当前原型随机源错误路径直接迁入生产。
应使用经审查的、支持失败封闭的随机源接缝；如底层算法要求 infallible RNG，
先经可失败系统随机源取得种子，再使用经审查的 CSPRNG，不手写密码算法。
需要错误注入证明失败不发送 share、不占用泄露的许可、不产生可复用半成品。
确认口令、标量、临时密钥、派生密钥与 Ticket 的生命周期及日志脱敏，
不承诺对所有底层副本实现可验证的物理内存擦除。

实际检查 Cargo.lock 与 cargo tree --locked -e normal --no-default-features -p sendmer：
当前根正常依赖图无 pakery、无 Argon2；iroh 已间接使用 AES-GCM、
Ed25519 和 zeroize，因此不能声称根项目完全没有密码学依赖。
隔离 PAKE feature graph 中的 pakery-spake2/test-utils 来自独立 dev-dependencies；
正式适配器的正常构建必须验证不启用确定性测试构造。
版本、依赖维护及常数时间、随机源、nonce、上下文和密钥清除需要普通审查确认；
本切片未重新选择库，未取得独立密码库审计证据，不以资源实测替代密码审查。

## 4. 所有权、资源账本与过期

候选控制生命周期：Published → bounded pre-auth connection → admitted KSF →
Authenticated → bounded provider preparation → local confirmations →
Accepted(one original handoff) → Core receive / at most one granted resume →
Used / Revoked / Expired → joined cleanup。

状态由单一 Registry/所有者维护，不把状态复制到另一份可独立授权的缓存。
工作持有独立容量许可；撤销/超时请求不代表工作实际结算。
所有锁内仅做固定范围状态转换，不跨网络、用户等待、密码运算或 Core I/O 持锁。
建议分开记录预认证连接、认证/KSF、等待确认、Core 准备、实际分享/接收、
停止后未结算清理及有限消息缓冲；各阶段均须有明确容量和独立的绝对期限，
避免攻击者通过便宜的连接占满认证工作或通过大量已认证未确认任务累积 provider。
KSF 不可抢占时，许可仍由实际工作持有；不能因外层任务停止而复用。
进程内全局限制不等于系统/多进程全局预算；第一切片不承诺 RSS 硬限制。

现有测试候选默认 Registry 最多 64 记录、4 认证许可、128 MiB KSF 预留、
滚动 60 秒最多 20 次准入；每邀请 5 次/60 秒且累计 20 次认证失败撤销。
64 MiB/工作使当前配置只有两个同时持有 KSF 许可的工作；控制连接另有 4 槽。
这些不是生产默认参数。资源账本必须独立纳入密码运算之外的内存、线程、socket、
Core 文件导入和缓存容量、确认等待、停止清理、消息上限及运行时。
确认前准备不可成为无界资源路径。网络输入只允许选择有限的已发布记录，
先限制长度/版本和未认证连接，再执行 KSF 准入。
生产监听的 deadline、限流、队列、清理与 worker 生命周期均须通过实测。

## 5. KSF 手工采样设计与实际结果（2026-12-09）

新增 tests/pake-prototype/control/approval/resource_probe.rs 与
tests/pake-prototype/measure-ksf.py。手工 ignored test 使用现有 password_scalar 和
实际 Gate/Registry，在同一进程建立 0、1、2 个工作，先取得许可后用 barrier 启动。
两个许可持有时第三个准入被拒绝，工作结算后再次准入成功。
不接受真实用户口令或文件；不运行网络、provider 或接收存储。

Linux 工具使用 Cargo JSON artifact 定位实际构建的测试二进制，每个样本启动独立进程，
通过 wait4 获取该进程峰值 RSS（KiB）、用户加系统 CPU 时间及父进程观测耗时。
0/1/2 各 5 次，交替顺序，合计 15 个样本；失败/超时或不匹配证据立即中止；
输出文件独占创建。Rust 测试记录实际批次耗时及各工作 KSF 耗时。
首次运行因 libtest 在证据行前添加测试名而拒绝解析，已修正并核验带前缀、
无前缀及错误前缀三种样例，再执行全部正式样本。未伪造或填补失败结果。

实际环境：Sprite sendmer-shutdown-20261126，Linux x86_64，AMD EPYC，
8 个可用逻辑 CPU，cgroup CPU/memory 配置为 max，Rust 1.99.1。
Cargo test profile，argon2/blake2 opt-level=2；不是生产 release 构建。
完整原始 JSON 见 [2026-12-09-invitation-ksf-linux-x86_64.json](evidence/2026-12-09-invitation-ksf-linux-x86_64.json)。

| 工作数 | KSF 预留 | 批次耗时中位数（最小–最大） | 进程 CPU 中位数 | 峰值 RSS 中位数（最大） |
| --- | --- | --- | --- | --- |
| 0 | 0 MiB | 0.003 ms（0.002–0.005） | 5.576 ms | 16,632 KiB（16,632） |
| 1 | 64 MiB | 169.831 ms（163.910–177.719） | 175.561 ms | 77,628 KiB（77,700） |
| 2 | 128 MiB | 191.847 ms（176.417–200.774） | 372.449 ms | 143,304 KiB（143,332） |

两个认证工作峰值 RSS 中位数约 139.9 MiB，超过 128 MiB 预留约 11.9 MiB。
这证明 KSF 预留不是进程 RSS 上限。批次耗时为 barrier 至工作结算，CPU 时间含进程其他工作；
父进程观测耗时从 Popen 返回至 wait4，受 10 ms 轮询量化及调度影响。
wait4 RSS 含进程启动和其他分配；不能用空闲峰值差额精确归因 KSF 内存。
样本数量小，仅给最小值、中位数和最大值，不给生产 p95/p99 或吞吐承诺。
未测生产 release profile、真实并发握手/网络攻击、Core 同时传输、
移动端或低内存设备、Windows/macOS RSS 或持续负载。

复跑命令（从仓库根，复用当前 Cargo 缓存）：

    python3 tests/pake-prototype/measure-ksf.py --samples 5 --output /tmp/sendmer-ksf-new.json

手工采样入口默认 ignored，不增加常规 CI 的资源性能执行次数。
不将测量结果用于降低 KSF 参数、放宽容量或新增固定性能门禁。

## 6. 后续开发顺序与验收

A1：先完成无测试构造的独立候选密码/可信 bootstrap 入口。固定公开 offer 编码、
新鲜 ID、词表与口令规范化、随机源失败注入、上下文及密钥生命周期；
正常依赖图不含 test-utils，默认根构建不变。普通设计/代码审查确认候选参数。
A2：提取可回收的连接/认证/确认/准备/分享所有者，独立资源账本、绝对 deadline、
真实用户确认回调、prepare cancellation/late handle cleanup。
先以单普通文件、手工定位和单 share 验证，不开放自动发现。
A3：接入已验收的原一次性交付、签名恢复许可和运行中取消，执行真实独立进程的
成功、错误口令、篡改、拒绝、过期、重放、连接压力、准备关闭与导出后结算验证。
真实生产配置需评估组合 RSS/CPU、长期连接、并发压力及失败资源回收。
A4：完成独立适用 CI、下游适配契约、文档和普通设计/代码审查后才考虑公开
可选 API/CLI 和 E13.1 阶段退出；D13.1 discovery 另立切片，延期真实设备验收不冒称通过。

## 7. 本次验收证据

Sprite 手工采样 15/15；完整隔离 PAKE 80 项通过、0 失败、2 项 ignored
（既有 child-only fixture 与新增手工采样）。严格 PAKE Clippy、Rust 1.91.0
专项 Rustfmt、根 Rustfmt、137 文件代码规模门禁、5 项门禁自测、
4 个邀请样本及 1 个指纹向量、diff --check 通过。

日志与原始证据 SHA-256：

- 原始资源采样：3205a224ad2d25341fa196c5eb987d39803f5f9bbce17e673d65441066cc9913
- 采样输出：e6ac63feb1ee9f08db5123146bd97aeb26bf7a0380d91e1e376adf30658e0c0d
- 完整 PAKE：b844dff00142111e17307dd92c01c5844da66f0247b6db8e99d07c1cae780a1f
- 专项 Clippy：8f0fb76bf7a711f5a3729f03b22c4e387916f83cb32bf72712490c006c63c811

根生产源码、依赖、锁文件、API、协议、资源上限及超时均未修改。
未重新执行完整 Sprite 根工作区；当前候选普通 CI、原生 PAKE CI（包括 MSRV、
macOS、Windows）、普通代码/设计审查为合并门禁。未发布版本。


## 8. 合并验收及主线复验（2026-12-09）

最终 head 235fcafb30451a3536fbc3f045868aed6da06f76 的常规 CI
48241124771 20/20、PAKE CI 48241125022 4/4 通过。
四个原生 PAKE Job 均为 80 项通过、0 失败、2 项忽略；手工资源采样 15/15
及原始 JSON SHA-256 已核验，普通设计/代码审查完成。
[PR #36](https://github.com/bruceblink/sendmer/pull/36) Rebase 合并至
24e34a0bf32ce1abfa056cbbd2e8f1f4c717606e，主线树
3c8bbb8e283fdc7e9b9fc78949d4730131e72872 与 Sprite 实测树一致。

合并后常规 CI 48244021459 20/20；PAKE CI 48244021525 首轮 macOS job
148097914122 在 receiver cancellation 后 replay 检查中失败，复跑
148104435365 在正常 resume 的 replay 检查中失败。
两次均为实际单次非阻塞 poll 返回空 admissions，预期一个 Authorization 拒绝，
并未观察到未经授权的准入成功。单次连接返回不能保证下一次非阻塞 accept 已就绪。
不能将主线标记为绿色或仅以反复复跑代替修复。下一候选统一有界同连接等待，
保持准确拒绝、EOF 和原绝对期限，需在新 head 取得 macOS 原生及完整 CI 成功证据。
详见 [21-invitation-bootstrap-candidate.md](21-invitation-bootstrap-candidate.md)。
