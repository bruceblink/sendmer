# E13.1-A1 独立密码协商与邀请 bootstrap 候选契约

状态：PR #37 未冻结独立库候选已完成验收并 Rebase 合并；未结束 A1。
不代表生产适配器、生产密码参数冻结或 E13.1-A1 全部结束。
基线 PR #36 已完成合并前 20/20 常规 CI、4/4 PAKE CI 和普通审查，
Rebase 合并至 24e34a0bf32ce1abfa056cbbd2e8f1f4c717606e。
合并后普通 CI 48244021459 20/20；PAKE CI 48244021525 存在第 5 节的
macOS 重放观察失败。本候选包含对应测试编排修订，不声称旧基线已恢复绿色。

## 1. 独立正常构建与共享实现

创建 adapters/invitation 中的 sendmer-invitation 独立 Cargo workspace，
edition 2024、MSRV 1.91、publish=false、独立 Cargo.lock。
不是根工作区成员，也不是根 crate 默认/可选依赖；尚无可运行网络服务或 Core 入口。
使用仓库中原候选固定依赖及已缓存 chacha20 0.10.2（rng、zeroize），
不增加根 crate 依赖、改变默认功能或修改根 Cargo.lock。
独立包的正常依赖图不启用 pakery-spake2/test-utils。
旧 tests/pake-prototype 通过独立库 path dev-dependency 使用同一实现；
该测试工作区因既有 RFC 9382 固定向量显式启用 test-utils，不能将其测试图
当作独立库正常图。固定向量和确定性构造留在原测试包。
共享 KSF_MEMORY_KIB 位于 shared/invitation/parameters.rs；
根生命周期测试以路径包含该无依赖常量，候选库包含同一文件，不引入第二份参数。
实际根 cargo package --list 确认包含该共享文件而不包含独立候选包。
此仓库相对路径契约适用于当前 publish=false 候选，不承诺可独立打包发布。

从原 exchange.rs 提取原 171 字节 Context、角色身份编码、
Argon2id v19 64 MiB / 3 iterations / 1 lane / 64 字节输出及 P-256 wide reduction；
保留非空且最多 256 字节的已规范化口令输入。
ReceiverStart/SenderStart 消耗式 finish 与 ReceiverPending/SenderPending 的
角色化确认类型封闭应用密钥；确认前不产生可用于加密交付的角色对象。
原 HKDF-SHA256 key/summary domain、AES-128-GCM、12 字节 nonce、
原完整 Context AAD、512 字节摘要及 4096 字节 Ticket 明文上限、单次消费规则不变。
已有 identity proof domain、固定 purpose 及字段拼接编码提取为共享函数。
这些是低层候选 primitive，调用者须先执行资源准入、角色/帧长度校验和真实用户确认；
确认后的密码能力对象本身不代表一次性交付的 Registry 授权或用户同意。
不公开原密钥、私有 Pending 构造或角色切换构造。Context/Scalar 等候选接口不冻结。
原同密钥错误 AAD 回归移入独立库私有测试，保留实际密文、nonce 及错误会话拒绝。

## 2. 随机源失败

真实 start_receiver/start_sender 使用可失败 getrandom::fill 取得一次新 32 字节种子，
再调用库 ChaCha20Rng 以满足 SPAKE2 的 infallible CryptoRng 接口。
不手写密码算法，不使用 UnwrapErr(getrandom::SysRng) 包装可能失败的系统调用。
系统熵失败返回 Error::Random，不产生 share、发布对象或接收尝试。
AEAD nonce 路径保持可失败；摘要密钥在尝试前消费，随机源失败也不得再用。
私有注入接缝覆盖部分填充后返回错误，不对正常公开入口提供确定性随机源构造。
秘密输入/种子和已有临时标量及密钥使用现有 zeroize 机制；不证明全部编译器、
寄存器、库内部缓冲或内存副本的物理擦除。密码库独立审计与参数安全性仍未完成。

## 3. 候选 offer、指纹与 attempt 绑定

仅支持手工定位候选；外部地址是候选连接位置，不能作为身份信任来源。
公开 offer 固定 91 字节：

    ASCII "sendmer/invitation-offer/v1" || NUL
    schema:u16 BE=1 || suite:u16 BE=1 || secret_mode:u8=1
    invitation_id:16-byte UUIDv4
    expires_at_ms:u64 BE
    sender_ephemeral_ed25519_key:32 bytes
    control_port:u16 BE (nonzero)

只接受精确长度、固定用途域/版本/套件/模式、有效 UUIDv4 位、
非零期限和端口、可解析且非弱 Ed25519 key。拒绝截断、尾随字节和未知 profile；
不接受 Ticket、口令、文件名或文件摘要。尚未替换公开 JSON 信封或 QR 规范。
发布由本地 PublishedOffer 生成新鲜 ID 及密钥，TTL 为 1..1,800,000 ms，
checked_add 失败拒绝；生产默认 10 分钟等策略仍由未来所有者决定。
指纹保持既有 SHA-256(domain || invitation_id || sender_public_key)；
只表示本次邀请的临时身份，不等于已授权。PinnedOffer 必须收到
**来自可信本地来源的完整 32 字节 pin**，禁止把网络自报指纹直接作为可信 pin。
墙钟 expires_at 检查仅为 preflight；不实现最终单调 deadline、60 秒跨设备容差或
真实用户确认。可信本地发布者必须在未来 Registry 统一执行原绝对有效期。

接收者通过 PinnedOffer 生成新鲜 attempt UUIDv4 和独立 Ed25519 key。
固定 80 字节 hello：

    attempt_id:16 || receiver_public_key:32 || SHA256(exact_offer_bytes):32

发送方从自己的 PublishedOffer 重建 Context，不采用网络提供的任意 Context；
拒绝不匹配 offer digest、错误长度、弱 key、同 sender key 和过期。
两端对同一 offer 与 hello 重建原 171 字节 Context。候选 ReceiverAttempt/SenderAttempt
分别签名或验证原 purpose 1/2 share 证明，实际绑定原 Context、角色及 SPAKE2 share。
签名、PAKE MAC 和 AEAD 各自验证，不把公开 hello 或临时 key 持有证明当作本地同意。
该接口不管理 attempt replay ledger；同一 hello 可被再次解析，必须由未来 Registry、
generation、一次性 handoff 与准入控制拒绝重放。真实 listener、短口令词表、
规范化规则（含版本绑定）、真实用户指纹核对与可信确认动作尚未接入。

独立 Python 固定向量与 Rust 实际回归一致：使用既有 UUID
b8a6e2d4-3f6b-4d84-b7d8-2c7b9f5a1e30、expires_at_ms=1790000000000、
Ed25519 公钥 d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a、
port=53318 以及上述固定 profile。offer SHA-256：

    28afceee4454b0fec37bcbe581782ea1561c6c44750301a6e466bb9f3c313a54

原 v1 指纹向量 27f00f97b1d4c369c7d693dbbbf31367e8130dd7e084f027e2400b7ade905dcd
保持一致。固定向量是候选验证，不是生产线协议冻结。

## 4. 正常构建回归及 CI

既有 PAKE 四 Job 矩阵增加独立库正常构建、无 test-utils feature graph、
独立库测试、Rustfmt 与严格 Clippy；旧 RFC vector 和真实 Core 原型测试保留。
新增独立库八项测试：真实随机发布/接收身份与签名 PAKE、固定 offer/指纹向量、
严格长度/profile/UUID/key/pin、修改 offer digest/attempt/身份、无效 TTL/过期及
发布/接收随机失败、PAKE 起始随机失败、AEAD nonce 失败及密钥消费、同密钥错误 AAD。
现有测试仍为 80 passed、2 ignored（child-only 与手工 KSF 入口）。
参数 profile 与历史 KSF 采样不改变，新增 3 个手工烟测样本仅验证 runner 可复用，
不取代或扩展此前正式 15 样本的统计结论。

## 5. 主线 macOS 重放观察阻塞

PR #36 合并后常规 CI 48244021459 20/20，PAKE 48244021525 为 3/4。
原 macOS job 148097914122 的
listener_live_core_receiver_cancellation_preserves_partial_store
在 tests.rs:238 观察到空 admissions 而非 [Err(Authorization)]；
同 Job 复跑 148104435365 的
same_session_resume_reuses_original_ticket_and_persisted_cache
在 resume.rs:41 同样失败。两次失败均为连接已完成后立即执行一次非阻塞 poll，
没有观测到未授权成功。真实 ListenerOwner.poll 有 WouldBlock/Interrupted 空结果分支。

统一 assert_replay_denied：只连接一次，以调用者原绝对 deadline 为界等待
同一 socket 被 poll 观察；每轮不允许非预期完成，有准入结果时必须严格等于
一个 Err(Authorization)，随后在同一 deadline 内核验 EOF。
真实恢复/取消测试复用原场景 deadline；无原场景期限的合成测试使用既有 DEADLINE，
不增加生产或原型 deadline 值。拒绝、缓存和终态断言保持不变。
该修订随当前候选提交；未另行修改生产 listener。
不能仅凭 Sprite 通过宣称 macOS 已修复；旧基线仍红，禁止跳过当前候选 macOS
原生复验。完整新 head CI 和普通审查须证明修复及新库均通过，才可合并。

## 6. Sprite 实测（2026-12-09）

环境 sendmer-shutdown-20261126，Linux x86_64。
正常独立库 build --locked --lib 通过；Rust 1.99.1、Rust 1.91.0 各 8/8
独立库测试及严格 Clippy 通过，正常 graph 无 test-utils。
完整 PAKE 最终 80 passed、0 failed、2 ignored；原失败目标回归 1/1（两格式），
根共享生命周期 Cargo 29/29，Rust 1.91.0 独立 -D warnings 生命周期 29/29；
根与 PAKE 严格 Clippy、根及两套独立工具链格式、144 文件规模门禁、
5 项 checker 测试、4 个邀请样本及 1 个指纹向量、diff --check 通过。
原默认和 no-default 根正常依赖图均无 sendmer-invitation、Argon2、pakery。
实际根打包清单验证共享常量存在、独立候选包不在发行清单。
首次独立库 Clippy 发现常量函数、文档、可见性及多余 clone，
修订后通过，未添加警告忽略属性。未在本候选重跑完整 Sprite 根工作区；
以当前 head GitHub 完整常规 CI 为门禁。

日志 SHA-256：

- 独立库测试：6531df60264d498b6be58dbe400f839adc009c0d0cdd982b5fb38005b00cd7ef
- 独立库 Clippy：edabf49f0fc1d2782bd73eb87351d40ff7422d45bb9e64d2aa392d2a905c24de
- Rust 1.91 独立库测试：85a94ca1336f971a8d8c96e53c86cbfb579aa2c8c7aa1a6dc4fb7200f7488048
- Rust 1.91 独立库 Clippy：e796cdfc9d2532b44f62d1185a4fd587da67e7646cc9f6ea21f0330989efe31e
- 最终 PAKE：f81072fd6ef0d17e843bfdc7736ea1dff2e62edfe65e5727dd7f679cd5794160
- 最终 PAKE Clippy：dadb0c94a29b724a9f7799fc91431fb71da81831b0e90b727851b54363269299
- 重放目标回归：389878deaa1a986610c8d1fb67299f6e6348e709d044fe2ccd74fc3d3dd3325a
- 根生命周期：07781016077dfaa11704d89c19d9fece41a1be92d165199a3ace62ac518e176b
- Rust 1.91 生命周期：7f4041d4f0f5063a89dd0038be0d6b26ddc4946078dcf3cd68e09791e6baa36e
- 根 Clippy：2fe9f686940a6fae217bd4938a6f379613ccb14b74f7e9e023a563a8af2e82a8
- 独立 feature graph：0a50b1956933b104db4aaa83bdb2de15f562d1f8193e6b5aa1812987c281cc5d

复验命令：

    cargo build --locked --manifest-path adapters/invitation/Cargo.toml --lib
    cargo test --locked --manifest-path adapters/invitation/Cargo.toml --all-targets
    cargo clippy --locked --manifest-path adapters/invitation/Cargo.toml --all-targets -- -D warnings
    cargo +1.91.0 test --locked --manifest-path adapters/invitation/Cargo.toml --all-targets
    cargo test --locked --manifest-path tests/pake-prototype/Cargo.toml --test exchange
    cargo clippy --locked --manifest-path tests/pake-prototype/Cargo.toml --all-targets -- -D warnings
    cargo test --locked --all-features --test invitation_lifecycle

后续 A1 继续完成真实 eff_large_v1 词表、无偏生成及规范化、绑定参数版本；
再按迁移方案评审 Registry 单调 deadline、可信确认及资源所有者。
不得仅凭本库通过启用生产邀请、开放端口、接受真实 Ticket、发布版本或结束 E13.1。


## 7. 合并验收（2026-12-09）

最终候选 head 888ff7573de39eed23d84a399568067ef0888f0e 的常规 CI
48248893540 20/20、扩展 PAKE CI 48248893637 4/4 均通过。
macOS job 148114103892 独立库 8/8、完整 PAKE 80 项通过、0 失败、2 项既有忽略，
原两处重放检查均通过。普通设计/代码审查完成，
[PR #37](https://github.com/bruceblink/sendmer/pull/37) 已 Rebase 合并至
0627d42dabb30a950f8cf831aa38aafd94eaa962。
远端主线树 363eee30d557c24f8ddab20b4f88ec558dda4927 与 Sprite 实测树一致。
合并后常规 CI 48251790231 20/20、PAKE CI 48251790220 4/4 均通过。
下一切片固定 EFF 词表、生成及规范化，将未冻结 91 字节 offer 迁移为
含版本描述符的 128 字节候选，见 [22-invitation-short-code.md](22-invitation-short-code.md)。
