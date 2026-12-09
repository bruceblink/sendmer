# E13.1-A 签名恢复授权及撤销竞争候选契约

状态：PR #34 隔离切片已完成验收并 Rebase 合并；新签名帧仍未冻结为生产协议。
基线 PR #33 已验收并 Rebase 合并至 3706c467b53f9e3395eb44c4042f8a01ea64ed42，
合并前常规 CI 48225159870 20/20、PAKE CI 48225159913 4/4；
合并后常规 CI 48226271226 20/20、PAKE CI 48226271213 4/4 均通过。

## 1. 适用范围和信任边界

PR #33 原接收者只检查原控制连接没有 EOF，不能据此判断发送方 Registry 仍活跃。
本切片在原隔离控制原型内增加由发送方明确签发的单次恢复许可，
复用现有 PAKE、双方确认、签名原语、一次性 Ticket、原 Share 与原控制连接。
仅可信本地配置的 Resume 模式进入新路径；非恢复 fixture 的交付顺序和语义不变。
不引入生产协议、发现、网络恢复服务或公开 API，不改变生产依赖、锁文件或资源限制。
下述帧是隔离候选，并非生产协议冻结或兼容性承诺。

## 2. 签名帧与原会话绑定

在隔离 SMI3 framing 增加 ResumeRequest（kind 11）和 ResumeGrant（kind 12），
各 body 严格为 64 字节 Ed25519 签名，读入前验证消息顺序及长度。
恢复模式在 Envelope 后、最终 Receipt 前只接收一次 ResumeRequest 并返回 ResumeGrant；
非恢复模式仍直接期待原 Receipt。没有新的 Ticket、明文密码、设备发现或再次交付。

沿用原 proof_bytes 的域分离、Context 编码、purpose 及固定长度字段。
ResumeRequest purpose=7，ResumeGrant purpose=8。
两者签名绑定原 Context（含邀请 ID、attempt ID、身份与既有上下文字段）、
原内容摘要 digest、双方完整签名确认帧、原加密 Envelope 的 SHA-256 digest，
以及固定恢复序号字节 1。Grant 另绑定完整 Request 签名。
原签名确认帧已经绑定 PAKE transcript。只有原接收方签名密钥能签发对应请求，
只有原发送方签名密钥能签发对应许可；使用现有 verify_strict 规则。
修改确认、上下文、Envelope digest、签名或角色用途均不能通过。
签名请求是已认证接收方的恢复声明，不是远端实际 Core 终态、磁盘持久性或用户意愿的独立证明。
本切片不信任该声明为 CoreOutcome::Cancelled 或 RetryableFailure。

## 3. 原邀请授权与撤销竞争

Gate 仍持有原 accepted 交付结算义务。验证 Request 后调用 Registry.grant_resume，
在同一个 Registry 锁内使用现有单调时间规则、owner/generation 检查、原 session、
Accepted(active=true) 和终态检查，并对该 Entry 原子设置 resume_granted。
这是一次性恢复许可的线性化点。最多发放一次，重复请求不返还授权；
签名生成或网络写入失败也不返还许可，失败交付沿用原保守结算。
该许可不会改变 Accepted 的 active 标记，不开放原 retry 状态转换，不允许第二次 handoff。
Registry 的终态、过期、撤销、替换记录与跨 Registry 约束仍然有效。

接收者在原本地 Core 真实部分进度、合法 Cancelled、实际返回及持久缓存检查后，
才请求恢复。验证 Grant 是第二次 Core 调用的必要条件。
接收者将 Wire 截止时间收紧为原控制截止时间与原 20 秒 Core 预算中较早者；
不延长原预算。Grant 后重新检查原连接及期限，使用同一已解密 Ticket 和原精确配额。
两次 Core 调用仍是不同事件 session；成功完整导出后使用原 Receipt 结算 Used。

撤销先于 Registry 许可时拒绝许可；许可先于撤销时许可可能已发出，
但发送所有者仍只停止对应 Worker/Share，撤销不得被迟到完成覆盖。
真实测试分别验证撤销发生在请求前以及 Grant 已验证后、第二次 Core 尚未调用时：
先完成发送方定向停止与 join，释放可信本地观察屏障，接收方拒绝第二次调用，
保留原缓存。该观察屏障不是生产授权渠道。
Grant 与后续 socket liveness 检查不是分布式原子事务，不能保证网络在途字节消失，
不能撤回已交付 bearer Ticket，也不证明许可后已开始的接收、最终原子导出与撤销的所有竞争。
下一切片应独立验证许可后实际运行的第二次 Core 的取消与终态竞争。
不把本地缺失范围等同于线上 provider 请求，不声称生产恢复安全或完整 E13.1 已验收。

## 4. 真实验收（2026-12-09）

Sprite：sendmer-shutdown-20261126，Linux x86_64，Rust 1.99.1。
新增五项回归：两项共享 Registry（一次性、跨实例、过期/generation 及撤销竞争）、
签名绑定与角色混淆拒绝、帧顺序/长度拒绝、真实 Grant 后撤销拒绝第二次 Core。
原真实同会话恢复及 Grant 前撤销继续通过。
恢复相关测试共 7/7；真实恢复重复 3/3，每项覆盖 Legacy/TM1，合计六个真实场景。
完整 PAKE 74 项通过、0 失败、1 项原有子进程入口 ignored。
共享生命周期 Cargo 28/28；Rust 1.91.0 及 Rust 1.99.1 独立编译
-D warnings 并分别真实运行 28/28。
严格 PAKE 与根工作区 Clippy、根及专项 Rustfmt、Rust 1.91.0 专项 Rustfmt、
135 文件代码规模门禁（600/120）、5 项门禁自测、4 个邀请样本与 1 个指纹向量、
Git diff --check 均通过。拆分原 peer.rs 的交付模块以保持门禁，不改变旧路径顺序。

实际正常恢复仍观测到持久 collection 缓存 262,239/262,702 字节，
不能视为用户载荷量或网络节省。候选没有重新执行完整根工作区测试，
根完整 313 项证据属于已合并 PR #33 基线；当前候选完整普通 CI 是必需门禁。

日志 SHA-256：

- 恢复相关测试：8ca701a3d9942756c52205822e611031879aa819423ac7d109b3ee069c685003
- 完整 PAKE：185b62f5ed65f66ca0bf012b071921c6ad98745800bb86845d05cae2ac21b232
- 真实复验：86083408a946d55cf55aac60ff3c43cd7cd1a8bc043fc04e50d2217554d110be
- PAKE Clippy：51debacd35da00ba4bb4318647972415b88836321f70b30f339a0d6609140829
- Cargo 生命周期：8c6bc11a8f29ab19bbf5cd69a91843adfdbc77a507740a62fcf11b1b24fe885c
- 根 Clippy：3dc8e12f3d51e2ef199e0b8fd5c8dd734087278fbeeec570264a58ea4794bf62
- Rust 1.91.0 独立生命周期：e0afa77bcd2566655a7d08ac67e473899f14b2a8208d2b34268b854633258ca1
- Rust 1.99.1 独立生命周期：d147656b1b67b1d080ab16cabb14eab7be97b154cbf4513609e4575def3e7c38

复验命令：

    cargo test --locked --manifest-path tests/pake-prototype/Cargo.toml --test exchange resume_ -- --nocapture
    cargo test --locked --manifest-path tests/pake-prototype/Cargo.toml --test exchange
    cargo clippy --locked --manifest-path tests/pake-prototype/Cargo.toml --all-targets -- -D warnings
    cargo test --locked --all-features --test invitation_lifecycle
    cargo clippy --locked --workspace --all-features --all-targets -- -D warnings

合并条件：准确候选提交全部普通 CI、原生 PAKE CI（含 Rust 1.91、Windows、macOS）、
普通代码审查及无未解决实质性缺陷。不放宽原门禁，不提前发行。


## 5. macOS 原生 CI 阻塞修订（2026-12-09）

原候选 c6f9707732f7ec79702d97c3dbe9f6a86405900d 的常规 CI
48228429593 20/20 通过；PAKE CI 48228429700 为 3/4。
macOS job 148045868303 的恢复请求前撤销测试返回 Err(Io)，原断言要求 Err(Closed)；
73 项通过、1 项失败、1 项原有忽略。原日志未提供具体 OS errno，
不能断定底层系统调用错误类别。代码确认原请求路径在发送 ResumeRequest 之前
未检查已可观察的 EOF，可能向已关闭控制连接写入。

修订在 ResumeBinding.request 的签名及写入前调用原 Wire.resume_boundary。
已观察的 EOF、异常或意外数据阻止请求；空闲连接检查不是恢复许可，
仍必须验证原 ResumeGrant 签名，并保留许可后的连接与期限检查。
增加实际 TCP 半关闭回归：对端写侧关闭、读侧保持开放，接收方确认 EOF，
断言请求返回 Closed 且对端没有收到请求字节。
未知 I/O 错误保留 Io 分类，仅记录 ErrorKind 与 raw_os_error 的稳定诊断字段，
不记录地址、帧内容或 Ticket；不将未知错误统一改为 Closed。
保留原 Legacy/TM1 许可前后撤销、无第二次 Core 调用、缓存及签名断言。

Sprite Linux x86_64 / Rust 1.99.1 修订后恢复相关测试 8/8，
完整 PAKE 75 项通过、0 失败、1 项原有子进程入口 ignored；
真实恢复回归 3/3（各含 Legacy/TM1），专项严格 Clippy、
根和专项 Rustfmt、Rust 1.91.0 专项 Rustfmt、135 文件代码规模、
5 项门禁自测、邀请设计向量与 diff --check 通过。日志 SHA-256：

- 恢复相关测试：ecb3548189a0e2c4108e41adae7c2d9ec544fc4f90363d33febf1e48c3ebc584
- 完整 PAKE：9ae9c49298e2b79db16303625742d590101fd819aa8b9b2c6695d2ea01855fda
- 专项 Clippy：47767bf836e5a04d59868be717d56ee33420c5bc605b8c09e79c3b115ad633a8
- 真实恢复复验：c843ddfc59c9347d36395c4bbc432753e0bfd4839b989ceea4975fc1a0c55435

无生产 Core、公开 API、帧格式、依赖、配额或超时变更。
不宣称该修订已通过 macOS 原生复验；准确新提交全部 CI 与普通审查仍为合并条件。
原始失败的具体平台错误码仍未知，不把 Linux 成功或连接预检视为全部撤销竞争已解决。


## 6. 半关闭回归的 macOS 测试编排修订（2026-12-09）

第 5 节修订 head 00065d63c159ee37ec1efc7bee92719d001cec0a 的
PAKE CI 48230553741 中，macOS job 148052995738 的原许可前撤销场景、
许可后撤销和正常恢复均已通过。新半关闭回归在 delivery.rs:367
于对端 drop 后设置 SO_RCVTIMEO 时返回 EINVAL（OS 22，InvalidInput），
该 Job 因此为 74 项通过、1 项失败、1 项原有忽略。
这是新测试套接字初始化顺序的可核验平台差异，不能归为原失败的系统错误码。

仅将新半关闭回归中的两个读取超时设置移到连接仍完整时、shutdown(Write) 之前。
仍等待实际 EOF，再执行真实恢复请求路径，要求 Closed，最后从对端读取 EOF，
证明未发送任何请求字节。没有放宽断言、扩大超时、重新分类错误或修改第 5 节授权逻辑。

最终 Sprite Linux x86_64 / Rust 1.99.1 实测恢复相关 8/8、
完整 PAKE 75 项通过、0 失败、1 项原有子进程入口 ignored，
严格专项 Clippy、根及专项 Rustfmt、Rust 1.91.0 专项 Rustfmt、
135 文件代码规模、5 项门禁自测、邀请设计向量及 diff --check 通过。
日志 SHA-256：

- 恢复相关测试：282bbbbe3c9f11daab092caaeb8f89620ca397e47c7453434b1ca9d77b820b8a
- 完整 PAKE：94958c1ab01352d3627fb9e6e0b291c2ccea8f93e0430e753fafac23fc496dd2
- 专项 Clippy：bb2055e1c673b14943e4d9171b993474d158806e1b964a6dc074b3aba625d4ca

第 5 节修订的精确代码树 cb7b634cfa32964d951f391dceb9b96135625b8a
另已重跑完整根工作区 315 项通过、0 失败、3 项原有 ignored；
严格根 Clippy 与无默认特性检查通过。根测试日志
58e949d04f10e535cee78720a2f9c37b46e5959455af58fbc1a1c2d786eb7213，
根 Clippy b577d92fec50e8c5e8f7050c25109efe475e0a2512c4086ccc64b360a5f47397，
无默认特性 8b1fd2394f7b6f177ede882431154a419bd9f404f00add314c912e91a7fc0ec0。
本次仅修改独立 PAKE 测试包中的新回归及文档，不冒称重新执行了最终树完整根测试。
仍需准确新 head 全部 CI（尤其 macOS 原生半关闭回归）及普通审查通过后合并。


## 7. 合并验收（2026-12-09）

最终 head cc23c6a2d256018d23581087ff4c7498402b1e59 常规 CI 48231578601
20/20、PAKE CI 48231578521 4/4 通过。macOS job 148056459288 验证原许可前撤销、
许可后撤销、正常恢复及半关闭零请求字节回归全部成功，75 项通过、0 失败、
1 项原有子进程入口 ignored。原 Err(Io) 的具体系统错误码仍未确定；
新半关闭回归的 EINVAL 已按第 6 节修正并原生验收。

Sprite 在最终代码树 6fb9757f67ae27ea3a10b9776a2d2787a4985054
重新执行完整根工作区 315 项通过、0 失败、3 项原有 ignored，
根严格 Clippy 和无默认特性检查通过。日志 SHA-256：

- 根测试：92c363a3cf89bb34111b5c89cb095b58063aa53228c98ea1928ab261d02f09d1
- 根 Clippy：8ff208724cf0c04081c037b021a39dac4e914bed652a41bbea2f278fdd6433e0
- 无默认特性：182e0273ab1d85020feb801d5e48b162fe456a7158fff856876f75864df8bcb0

普通代码审查完成，[PR #34](https://github.com/bruceblink/sendmer/pull/34)
已 Rebase 合并至 9bf7bcb689580ee94bed0440eb4eb55201daae90，主线树与实测树一致。
合并后常规 CI 48232655639 20/20、PAKE CI 48232655768 4/4 均通过。
下一切片见 [19-invitation-running-resume-revocation.md](19-invitation-running-resume-revocation.md)。
