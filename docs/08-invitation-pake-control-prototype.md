# E13.1 PAKE 控制通道与进程间验收原型

日期：2026-12-08。状态：隔离测试契约，生产协议尚未冻结。

## 1. 范围与复用

基于已合并 PR #22 的 RFC 9382 P-256 SPAKE2、候选 Argon2id、HKDF-SHA256 和 AES-128-GCM，
复用 tests/pake-prototype/exchange.rs 的密码学实现，不复制曲线运算或密钥派生逻辑。
新增独立测试进程与有界 TCP 控制帧，补充 Ed25519 临时身份密钥的持有证明。
所有密钥、口令、身份与 Ticket 载荷均属于本次测试，不进入生产 Core。仅新增独立测试包的
ed25519-dalek 2.2.0 依赖及相应锁文件；根 Cargo.toml/Cargo.lock 不变。

测试框架为双方生成不同的随机 Ed25519 种子，固定两个公钥、随机 invitation_id 和 attempt_id，
通过各自私有 stdin 管道提供种子和 171 字节候选上下文。每个独立子进程只持有自己的私钥，
核对该私钥对应的公钥与预先固定的角色公钥一致，并独立执行口令派生及 SPAKE2。
临时公钥的持有证明不等同于公钥来源可信：预固定公钥由测试框架提供，不是由未认证网络
消息自行声明。真实邀请信封规范化、可信指纹核对、公钥交换、发送方生命周期仍未接入。

父进程在两个仅绑定 IPv4 回环的 TCP listener 之间转发帧，作为可控故障注入代理。
代理能够观测及修改公开控制帧，但不参与 SPAKE2 计算，也不取得会话密钥。
这是本机真实网络 I/O 与真实独立进程验证，不是两台物理设备、生产监听服务或跨实现互通。

## 2. 候选消息帧

固定 9 字节头：4 字节 ASCII 魔数 SMI1、1 字节消息类型、4 字节无符号大端 body 长度。
接收端在分配 body 前检查魔数、当前期望类型和对应长度；body 最大 4124 字节。
不接受未知类型、旧版本、顺序错误或尺寸不符。完整读取头和 body 后才能处理消息。
以本次交换开始时的单调时钟确定 30 秒绝对截止时间；每次部分读写重新计算剩余时长，
不能通过持续提供部分字节延长期限。父进程另有同次测试的连接与进程回收期限；
失败、截断和超时不继续处理。该期限仅为测试控制通道参数，不修改 Core 的传输超时。

帧依次为：

1. ReceiverShare (1)：65 字节 P-256 SEC1 share、64 字节 Ed25519 签名，共 129 字节。
2. SenderShare (2)：65 字节 P-256 SEC1 share、64 字节 Ed25519 签名，共 129 字节。
3. ReceiverMac (3)：32 字节 SPAKE2 cA。
4. SenderMac (4)：32 字节 SPAKE2 cB。
5. Ready (5)：64 字节接收方对本次已绑定 transcript 的签名。
6. Envelope (6)：12 字节随机 nonce，加上 AES-GCM 密文及 16 字节认证标签；
   明文非空且最多 4096 字节，body 为 29 至 4124 字节。

身份签名输入使用 ASCII sendmer/invitation-identity-proof/v1 加 NUL、1 字节用途、
固定 171 字节上下文，以及用途确定的固定长度字段。用途 1 绑定 pA，
用途 2 绑定 pA、pB，用途 3 绑定 pA、pB、cA、cB。使用 Ed25519 库的 verify_strict
与预固定角色公钥验证。pA/pB 必须为 65 字节、0x04 前缀的 SEC1 编码，合法点检查
由 SPAKE2 库完成。发送方验证接收方签名后才执行候选 KSF；真实全局准入和内存上限
仍须在生产适配器中落实。

发送方先验证 cA 再发 cB；接收方验证 cB 后发 Ready。发送方验证本次 Ready 才加密交付
合成载荷，接收方成功解密且逐字节匹配 fixture 后才返回成功。
Ready 仅证明持有固定接收方私钥的一方签署了本次 transcript；不能证明恶意客户端实际执行
了验证，也不是接收用户或发送用户的主动确认。没有 Ready 或身份、口令、帧不符不得交付。
此切片不提供真实 Ticket 交付许可，不新增公开网络协议，也不改变 E13.1 双方用户确认要求。

## 3. 故障矩阵与验收

固定场景为 Clean、WrongPassword、WrongContext、ReceiverSignature、SenderSignature、
WrongOrder、WrongVersion、Oversized、Truncated、ReceiverMac、SenderMac、Ready、Ciphertext、
ReplayMac，共 14 项。每项重新建立两个独立进程、TCP 连接和随机上下文。
其中 ReplayMac 将先前成功会话的 cA 替换进新的认证；不是复用原密钥。

正常场景要求两端成功、完整消息顺序及载荷完全相等。故障场景检查目标进程在拒绝处关闭
连接，不产生后续消息，且报告预期的稳定错误分类；另一进程不能错误完成。
Ciphertext 场景中发送方已发送合成密文并正常结束，接收方必须拒绝篡改的密文；
不将发送成功当作接收成功。父进程只接受明确的受控结果，不将任意非零退出或 panic
视为正确拒绝。子进程专用 ignored 测试由矩阵显式启动；所有子进程都有 kill/wait 清理保护。
日志只记录固定场景、角色与错误类别，不记录密钥、口令、Ticket 或原始帧。

本轮 Linux x86_64、Rust 1.99.1 实测：矩阵连续重复 3/3 通过（42 个场景），
重复日志 SHA-256 a818f61d091139d1edd0c33d6deb0bc32b0f860bdb4a064317c9750f8857820d。
修正 Rust 2024 上下文关键字 raw 与现有 tree-sitter 检查器的不兼容后，完整专项回归
13 项通过、1 项子进程专用入口 ignored；最终矩阵仍通过 14/14 场景。
最终日志 SHA-256 cb8d86ca321f5c7f84180d6711ae33e57da247e21a7fe3ecf557107612a87880。
专项 Clippy 和代码大小检查通过（118 个文件）。未修改检查器或放宽门禁。

复跑命令：

```bash
cargo test --locked --manifest-path tests/pake-prototype/Cargo.toml --test exchange -- --nocapture
cargo test --locked --manifest-path tests/pake-prototype/Cargo.toml --test exchange control::loopback_control_exchange_matrix -- --exact --nocapture
cargo clippy --locked --manifest-path tests/pake-prototype/Cargo.toml --all-targets -- -D warnings
```

沿用独立 PAKE CI，验收 Rust 1.91 和 Linux/macOS/Windows stable 的真实进程与回环 TCP 行为。
本轮本机测试不代替这些原生目标的待执行验收，也不代表候选密码库已独立审计。

## 4. 后续切片

[PR #23](https://github.com/bruceblink/sendmer/pull/23) 已通过普通 CI 20/20、PAKE 专项 CI
4/4 和当前提交代码审查，并合并。后续授权整合与 SMI2 实验帧见
[09-invitation-pake-authorization-prototype.md](09-invitation-pake-authorization-prototype.md)。
本文件保留历史 SMI1 验收证据；不要将原六帧流程解释为双方用户确认。

将已验证的帧与密码学原型同生命周期契约结合：可信邀请身份绑定、限流、单次准入、
单调过期检查、发送方及接收方确认、撤销、一次性授权交付、失败交付终态和秘密清理。
随后用真实 sendmer Ticket 调用现有 receive API，验证文件内容与缓存清理。
控制面远端定位、短口令词表及完整生产协议仍需明确，不将合成测试模型直接接入默认构建。
直接 Ticket 二维码与 PNG 分享继续保留为独立功能；不修改 RoamSend。
