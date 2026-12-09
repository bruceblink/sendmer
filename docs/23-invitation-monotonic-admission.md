# E13.1-A2 本地发布所有者、单调期限与认证准入候选契约

状态：PR #39 未冻结独立库本地所有者候选已验收并 Rebase 合并。
基线 PR #38 已验收并 Rebase 合并至 fdffa3884a7af904485ee25150340dd91d114ab4；
合并前常规 CI 48254717292 20/20、PAKE CI 48254717320 4/4，
合并后常规 CI 48258750274 20/20、PAKE CI 48258750335 4/4 均通过。

## 1. 唯一状态机与范围

将原测试实现及其回归迁至 shared/invitation/lifecycle：
mod.rs、registry/mod.rs、tests.rs、registry/tests.rs。
根 tests/invitation_lifecycle.rs、独立 PAKE tests/pake-prototype/exchange.rs、
独立候选库均通过路径模块引用同一实现，不引入第二套状态机。
根正常构建未链接该候选；独立库不改变正常密码依赖。
源码内保留原 confirmation/handoff/receipt/retry 的测试契约和回归；
未在正常候选中编译开放后续未接入的转换。没有将网络声明作为可信 CoreOutcome，
没有暴露原始 Registry、Publication、Permit、Session 或绕过确认的 Ticket 访问接口。

新增 adapters/invitation/src/admission.rs：
AdmissionOwner 持有一个 Registry；PublishedInvitation 借用原所有者，
持有原 PublishedOffer、ShortCode 及不可克隆的本地 Publication token。
普通 publish 采用原默认 600 秒，也接受已存在 TTL 上限内的本地毫秒配置；
生成失败不发布记录。调用方只能本地展示公开 offer 和显式读取短口令，
不通过网络创建本地所有者或调用 publish。每个服务必须使用单一可信所有者；
本模块不是进程全局、多进程或分布式资源限制，不能据此声称所有入口均有准入。

原默认每所有者 64 个登记记录、4 个认证工作槽、128 MiB KSF 预留，
64 MiB/KSF 工作使当前实际同时准入上限为 2。
保留全局 20 次/60 秒、每邀请 5 次/60 秒与累计 20 次失败撤销规则；
拒绝的准入不新增工作许可，已准入工作无论成败均占据滚动准入槽。
KSF 预留不是进程 RSS；网络连接/缓冲、等待确认、Core 准备和传输预算尚未接入。

## 2. 权威期限与 publication generation

publish_for 在创建 offer/随机短口令之前捕获本地 Instant 和墙钟。
原 offer expires_at_ms 仍用于接收侧 wall-clock preflight/展示，
发送侧 bind_hello 只解析固定长度和原 offer 绑定，不使用网络或墙钟作最终授权时钟。
Registry.register_owned 从最初 publication Instant 计算绝对 deadline，
再在锁内检查 observed_now；不把注册时的较晚观测时间作为新 TTL 起点。
正常 Registry.new_live 在每次持锁状态转换中采样实际 Instant::now，
与已有样本取最大值；公开 owner API 不接收调用方指定的 Instant。
共享回归可使用内部注入时钟验证精确边界，不代表网络可推进本地时钟。
到期、撤销和清理不得使原 token 对替换记录生效。
Publication token 绑定 Registry 实例、原 invitation_id 及内部 generation；
准入和撤销检查都在同一锁内核验 generation。Session 仍绑定原 Registry、
generation 和 attempt。重新登记须使用本地生成的新鲜 wire ID；
generation 不替代网络随机 ID 或完整防重放机制。

## 3. 实际认证所有权

在可信本地发布对象上调用 admit(hello, receiver_share, signature)：
验证固定 hello、原 offer digest、接收公钥合法性及原 share 签名。
这些低成本检查不代表用户同意；尚未执行网络 pre-auth 连接容量控制。
随后在 Registry 准入原 (receiver_id, attempt_id)，返回不可克隆 Admitted。
实际 Argon2id 与 SPAKE2 起始在 Admitted.start 中执行。
原许可随 Admitted → AwaitingMac → AwaitingReady 一起移动；
开始及完成 KSF/PAKE share 后、验证 MAC 前后、验证 Ready 前及实际
finish_auth 时均检查单调期限/原记录。已有密码 primitive 与参数不变。

仅在 MAC 验证成功后发出原 sender MAC；随后验证 purpose=3 Ready
绑定原 65 字节 receiver/sender share 及两个 32 字节 MAC。
真实 ReceiverAttempt.sign_ready 要求已确认的 Receiver 密码对象与当前 Context 匹配，
并校验字段长度；签名仅为原临时 key 持有证明及 transcript 确认，
不是可信本地用户确认。
发送侧必须实际验证 MAC 和 Ready，才通过唯一 Permit 完成 Authentication::Verified，
释放 KSF 预留并生成 Authenticated。该对象只提供经 Registry 再检查的 Context，
内部 Sender 密码对象不向调用者暴露，不提供摘要加密、Ticket 加密或传输能力。
释放未继续结算的 Authenticated 保守撤销原 publication；原 generation 检查有效。
错误、放弃和过期消耗原失败路径，已过期/撤销的记录不被迟到结算复活。
撤销、过期、reap 和 close 不提前释放尚被实际工作持有的许可；
close 阻止后续登记和准入并撤销活跃记录，不是 worker join。
检查与发送之间仍可能发生撤销，当前没有生产网络写入；
不保证 Argon2 可抢占、不保证物理内存完全擦除或硬实时关闭。

## 4. 回归与边界

新增三个共享 Registry 测试：
- 原 publication token 跨 Registry、过期重建及旧 worker 不能影响新 generation；
  过期旧许可仍占槽直至释放，真实认证 Session 检查原所有者和终态。
- 延迟登记不能延长原 deadline，恰到期限拒绝仍保留的许可。
- live Registry 在锁内读取真实单调时钟。

新增五项独立库 owner 回归：
- 真实随机 offer/六词及签名 PAKE/MAC/Ready；两份实际 sender admission
  持有许可时第三份被拒绝，MAC 成功后仍占许可，Ready 结算后才重新准入；
  已认证未授权对象释放后拒绝重入。
- 定向 revoke 和 owner.close 不提前释放许可；实际持有者退出后容量释放。
- 不受网络/展示墙钟影响的过期、迟到登记拒绝。
- 错误 share 签名与错误 Ready 不能认证成功。
- 已有正确 MAC/Ready 签名但原 deadline 到达时仍拒绝认证。

共享原 29 项回归全部保留，新增三项为 32 项。
原隔离 PAKE/Core 真实回归仍执行；正常新 owner 本切片只覆盖真实密码运算，
不是新的生产端到端文件传输。旧低层密码函数仍保留用于未冻结候选和既有夹具，
本模块不声称可以阻止可信本地调用方故意绕过 owner。
需要后续独立评审真实用户确认、预认证网络资源/消息准入、
网络控制连接截止时间、准备阶段取消和晚到 handle 回收，再接入 Core。

## 5. 实际 Sprite 验收（2026-12-09）

环境：sendmer-shutdown-20261126，Linux x86_64。
独立库正常构建通过，Rust 1.99.1、1.91.0 各 51 项通过、0 失败、0 忽略；
两套独立库严格 Clippy 通过。根共享生命周期 Cargo 测试 32/32；
根工作区严格 Clippy 通过。完整 PAKE 83 项通过、0 失败、2 项原有忽略。
独立正常依赖图无 test-utils，根生产源码、根/独立/原型 Cargo.toml 和锁文件均未修改。
根 cargo package --list --locked 核验共享源码及共享常量完整包含、
独立包不进入根发行清单。初次编译的消耗式状态 lifetime 声明和严格 Clippy
可见性、const、锁作用域问题已修正，无新增忽略规则。
共享 registry 测试拆分为独立 publication 模块，不放宽 600/120 门禁。
未重跑完整根工作区测试；该项由新 head 的完整 GitHub 常规 CI 验收。
专项严格 Clippy、根无默认特性检查、三套范围 Rustfmt、149 文件规模门禁（600/120）、
5 项门禁自测、4 个邀请样本及 1 个指纹向量、Git diff --check 均通过。

最终日志 SHA-256：

- 独立库测试：cfa60e6ed07ca75ca78b848c4a92694cb0d13b2c5a2ab41b8edbc6c79c3970d9
- 独立库 Clippy：801d08034ff6591adb788cbafdc7a2493e43c7033df98b8194a81a6cff8b9260
- Rust 1.91.0 独立库测试：b0b2819bec155b665ba4e75205024a6ab74a09f3ee2c867ac069e2b9e775765e
- Rust 1.91.0 独立库 Clippy：f2ecdcdd99c1f1aa6a88921b1b833abdf73e9ba12c8f0207fcba9787ac51402b
- 共享生命周期：9db5b50fe8b5a221a86e1cdb90a67f353a0d3742e443aeb0f54d29ef63d0dbf7
- 根 Clippy：6ca3fcc21fde24386e6894889e4d4d919c172753ba5590236cc96b2ff983c8df
- 完整 PAKE：094fe462e08cd1eb6781d74c88a5660398eb896eadc4f7e16589b50dbc64ca74
- PAKE Clippy：da5b3c912a4e3da4a56dbdac4da9517593f5b2a80f1c438e04352e40445294c6

复验命令：

    cargo test --locked --manifest-path adapters/invitation/Cargo.toml --all-targets
    cargo +1.91.0 test --locked --manifest-path adapters/invitation/Cargo.toml --all-targets
    cargo clippy --locked --manifest-path adapters/invitation/Cargo.toml --all-targets -- -D warnings
    cargo test --locked --all-features --test invitation_lifecycle
    cargo test --locked --manifest-path tests/pake-prototype/Cargo.toml --test exchange
    cargo clippy --locked --manifest-path tests/pake-prototype/Cargo.toml --all-targets -- -D warnings

当前准确提交全部普通 CI、扩展原生 PAKE CI 及普通审查为合并条件。
不放宽门禁，不发布版本。


## 6. 合并验收（2026-12-09）

最终候选 head fb15d207bb3d961c7f7351ae9b8a3893b5c8b583 的常规 CI
48264008401 20/20、扩展 PAKE CI 48264008541 4/4 均通过。
macOS job 148164692825、Windows job 148164692757 均通过独立库 51 项、
完整 PAKE 83 项、0 失败、2 项原有忽略。普通代码审查完成，
[PR #39](https://github.com/bruceblink/sendmer/pull/39) 已 Rebase 合并至
9be4ece01aef411e037380f8aa098591b756d1ef，主线树
9777f9e7de564cd67c35135c6300dc348cd8e66e 与 Sprite 实测树一致。
合并后常规 CI 48265645553 20/20、PAKE CI 48265645448 4/4 均通过。

另在相同候选树执行完整根工作区 cargo test --locked --workspace --all-features：
319 项通过、0 失败、3 项既有 ignored，包含文档测试。日志 SHA-256：
d7eec64fc4a5e3e640019416dfa7fcade2163d788e7499328f62791314e5fac5。
下一切片见 [24-invitation-local-consent.md](24-invitation-local-consent.md)。
