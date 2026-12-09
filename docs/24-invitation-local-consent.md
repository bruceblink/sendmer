# E13.1-A2 可信本地决策与一次性授权预留候选契约

状态：PR #40 未冻结独立库候选已验收并 Rebase 合并。
基线 PR #39 已验收并 Rebase 合并至 9be4ece01aef411e037380f8aa098591b756d1ef。
合并前常规 CI 48264008401 20/20、PAKE CI 48264008541 4/4；
合并后常规 CI 48265645553 20/20、PAKE CI 48265645448 4/4 均通过。

## 1. 范围与统一证明编码

复用原 AdmissionOwner、PublishedInvitation、Registry、Offer/ShortCode 与 PAKE。
正常独立库从已认证会话开放本地确认、原一次性接受和失败结算；
仍不开放 Core 完成/重试转换或生产网络服务。共享状态机的原确认/接受/失败结算
从测试范围进入正常候选编译；不建立第二份状态机。根 crate 的正常生产路径不链接候选。

接收端新增消耗式 ReceiverHandshake → AwaitingSenderMac → ReceiverAuthenticated。
从原 ReceiverAttempt 及 ShortCode 生成实际请求、验证 sender share proof、
验证双方 MAC，生成原 purpose 3 Ready 签名并保留实际 transcript。
不接受调用方提供的任意 transcript 作为该类型的认证输入。
接收端从本地墙钟和原 offer 期限估计剩余时间，限制在原 30 分钟上限内，
再固定本地单调 deadline；各密码、摘要、决策边界检查期限。
不把这个本地估计当作发送端权威期限，也未实现跨设备墙钟容差。
接收端实际 KSF/连接资源所有者仍须后续实现，不能从发送 Registry
的容量推断接收资源已受限。

ApprovalTranscript 固定 receiver share 65、sender share 65、receiver MAC 32、
sender MAC 32 字节。共享原 proof domain、Context 和 purpose=4/5：
摘要 SHA-256、单字节决策 0/1，接收决策另绑定完整原允许的 sender decision。
签名帧固定 65 字节（决策 1 + Ed25519 签名 64）。
严格长度、角色、公钥、用途、原 Context、原 transcript 和原摘要校验；
接收决策必须引用允许的发送决策。旧隔离 PAKE 原型使用同一证明编码，
保留原 frame kind、控制流程和恶意输入回归。低层 proof 函数不构成准入或本地同意；
正常 typed 路径不由网络指定 purpose 或选择本地 Decision。

## 2. 加密摘要及本地上限

FileSummary 固定 50 字节，沿用原单普通文件真实夹具的候选格式：

    schema:u8=1 || root_kind:u8=1
    file_count:u64 BE=1 || size:u64 BE || root_hash:32 bytes

发送端 Authenticated.prepare_summary 接受可信本地准备的 FileSummary，
检查 Registry 存活，用原一次性 summary key 加密，再次检查原 session。
接收端先检查密文准确长度（50+16 字节 tag）、原 AEAD 及 Context AAD，
严格解析固定摘要、根类型、文件数和可信本地最大字节数。
拒绝超长、截断、篡改、非单普通文件或超限摘要。不会接受对端覆盖本地上限。
不包含文件路径、口令或 Ticket，也不在用户确认前返回应用密钥。
当前 summary 由本地调用方提供，还未绑定实际 Core 导入快照与 SendHandle；
不能将它当作已验证实际文件内容或最终配额证明。

## 3. 本地决策、一次性预留与失败关闭

ConfirmationView 暴露原 invitation_id、attempt_id、对端临时指纹和已绑定摘要。
指纹沿用既有候选 fingerprint(domain, invitation_id, peer_key)；不是永久设备身份。
发送者先显式调用 SenderConfirmation.decide 的可信本地回调；
没有默认 Allow。回调不持 Registry 锁，允许或拒绝由返回的 Decision 决定，
实际记录决策时仍检查原 Registry owner/generation/session/单调期限和撤销。
签名决策只有在相应 Registry 转换成功（拒绝产生 UserRejected 终态）时返回。
若用户等待过程中撤销或过期，不返回允许签名。

ReceiverConfirmation.decide 必须先验证原发送者允许签名；
签名无效或发送者拒绝，不调用接收方本地决策。
随后调用可信本地回调，复查本地 deadline，签名原接收决策，
允许时产生 ReceiverAuthorized；它只表示接收方本地允许，
不证明发送方接受该决策。调用方必须由真正本地 UI 或等效可信决策源
提供回调；库不能证明用户实际点击，也不能阻止可信宿主故意自动允许。

AwaitingReceiverDecision.authorize 验证接收者原签名及其绑定的
sender decision/summary/transcript/Context，原 Registry.confirm 后
调用原 Registry.accept。两次操作各在权威锁内检查，
期间若撤销赢得竞争，accept 仍须失败。
仅接受成功生成不可克隆 Authorized，check_live 检查原活动 Accepted 状态；
不会返回 Sender、Receiver、应用密钥、bearer Ticket 或 Core handle。
当前仅是一次性授权预留，不是实际加密交付。
Authorized.abandon 或 Drop 调用原 fail_handoff，仍有效的原预留消费为 Used；
后续 Authenticated Drop 不可将 Used 变回 Published。
撤销/过期后的迟到结算保持失败关闭。检查与实际网络发送之间仍可能发生竞争；
不宣称已实现远程 Ticket 撤回、真实网络取消或已完成生产授权交付。

## 4. 回归

新增九项独立候选测试，通过实际随机 offer、六词与签名 PAKE 建立认证，
执行真实 AEAD 摘要及双方签名决策：
双方允许只产生一个原会话预留，未交付放弃消费；发送者拒绝不触发接收回调；
接收者拒绝；摘要篡改、非法格式及本地上限拒绝；篡改发送决策不触发回调；
跨会话接收决策不可用于另一邀请；本地决策期间撤销或过期；
正确接收签名在发送权威期限之后拒绝；预留后撤销不重新开放记录。
共享原生命周期回归额外覆盖 check_accepted 在接受前、活动接受、
暂停重试、恢复及 Used 终态的区别，不改变原测试语义。

本切片未接入真实文件选择/人机界面、网络 pre-auth 容量、接收 KSF 所有者、
等待本地确认资源或 Core 准备阶段。下一切片应先实现可回收的连接/准备资源所有者，
绑定真实单文件导入摘要及原 SendHandle 后，再开放受约束的一次性交付。
禁止因已有 Authorized 类型而绕开 Core 摘要验证或用户确认。

## 5. Sprite 实测（2026-12-09）

环境：sendmer-shutdown-20261126，Linux x86_64。
正常独立库构建通过；Rust 1.99.1、1.91.0 各 60 项通过、0 失败、0 忽略；
两套独立库严格 Clippy 通过。共享根生命周期 32/32，根严格 Clippy 通过；
完整旧 PAKE 83 项通过、0 失败、2 项原有 ignored。
初次 Clippy 的 const 建议和根测试未使用 check_accepted 的警告已修正，
增加原状态检查断言，未增加忽略规则。
根生产源码、三个包的 Cargo.toml、Cargo.lock、现有生产协议、配额和 CLI 不变。
完整根工作区 319 项属于已合并 PR #39 的精确基线；
当前候选仅重跑共享根生命周期与根 Clippy，不冒称本候选完整根工作区通过。
专项严格 Clippy、根无默认特性检查、根及独立包格式、Rust 1.91 专项格式、
151 文件代码规模门禁（600/120）、5 项门禁自测、4 个邀请样本与 1 个指纹向量、
Git diff --check 均通过。

最终日志 SHA-256：

- 独立库测试：fc1a6c715ce455591d49cf95aa71915900d0c17915157081e3407472920722c6
- Rust 1.91.0 独立库测试：e6cc582267a4d3b6272411a4ed22ffbb79a105472c1f44ed244bf413742da326
- 独立库 Clippy：4df6cdf4c5f27a52f93545e5ccaeb9b303d178d6b7f4ab046e24abe111fdf965
- Rust 1.91.0 独立库 Clippy：05f55c5e7b3e2c3542370b838a0a6dda2b44b52c537a5101a436249abdf49550
- 根生命周期：ebd734450d841c38b880f7adc629f6d2697ab6d34fd0b1c0732d5bf600d31da7
- 根 Clippy：6a8caf477a27ccd3227be2267d3a666f1c7b54f404681ee457b3814bb4e9e198
- 完整 PAKE：69779910516f3550bd1219b62c960c212ac3d0994d329d990f0da035f4c0dc05
- PAKE Clippy：81a05fc8bb346037aa22945c5c2a47cfe1e284907b664dc423b7bfe0f1c2a1ea

复验命令：

    cargo test --locked --manifest-path adapters/invitation/Cargo.toml --all-targets
    cargo +1.91.0 test --locked --manifest-path adapters/invitation/Cargo.toml --all-targets
    cargo clippy --locked --manifest-path adapters/invitation/Cargo.toml --all-targets -- -D warnings
    cargo test --locked --all-features --test invitation_lifecycle
    cargo test --locked --manifest-path tests/pake-prototype/Cargo.toml --test exchange
    cargo clippy --locked --manifest-path tests/pake-prototype/Cargo.toml --all-targets -- -D warnings

当前准确提交完整常规 CI、原生扩展 PAKE CI 与普通设计/代码审查为合并条件。
不放宽门禁，不发布版本。


## 6. 合并验收（2026-12-09）

最终 head c468f747f70d8ac9a827880b68c182e46f5eb72a 常规 CI 48269497138 20/20、
PAKE CI 48269496880 4/4 通过。macOS job 148183384638、Windows job 148183385307
独立库各 60/60、完整 PAKE 83 项通过、0 失败、2 项既有忽略。
普通代码审查完成，[PR #40](https://github.com/bruceblink/sendmer/pull/40)
Rebase 合并至 ee877a61cbbf95b662eb6e3dd10456a916b5c2c3，
主线树 f20c9d9f455dad8ea9e95829922e3339b96e3eaf 与 Sprite 实测树一致。
合并后常规 CI 48272457259 20/20、PAKE CI 48272457028 4/4 均通过。
后续收敛至 v0.14.0 发行范围，见 [25-invitation-tcp-control.md](25-invitation-tcp-control.md)。
