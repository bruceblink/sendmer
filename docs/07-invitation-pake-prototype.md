# E13.1 PAKE 密码协商原型

状态：候选密码方案和真实密码学验证切片；不是生产邀请协议。
日期：2026-12-08。范围：sendmer，不修改 RoamSend。

## 1. 产品边界

PAKE 是正式研发方向，不因直接 Ticket 二维码而取消。两条入口独立：

- 直接 Ticket 分享（文本、二维码、图片）：原始 bearer capability 的编码载体，不经过 PAKE，不新增授权语义。
- 短口令邀请：先取得邀请定位信息，再使用 PAKE 完成密钥交换与相互确认。双方用户确认后才交付加密 Ticket，复用现有 Core receive。

PAKE 本身不提供远端寻址或中转。手工地址、局域网发现或后续受保护的 rendezvous 需要独立控制面设计。不得承诺仅凭六词口令就能在任意网络找到发送方。本切片不实现控制面、网络监听、真实 Ticket 生成或接收调用，也不改变生产协议和默认构建。客户端 UI 及真实设备测试不阻塞本机密码学切片。

## 2. 算法选型与依赖边界

候选：RFC 9382 Appendix B 的 P256-SHA256-HKDF-HMAC ciphersuite。SPAKE2 属于平衡型 PAKE；双方共享同一口令，适合临时对等邀请，不需要注册口令验证数据库。RFC 9382 是 Informational RFC，不是 IETF Standards Track；不据此宣称候选库已经通过独立安全审计。

以确切版本 pakery-spake2、pakery-core、pakery-crypto 0.6.2 的 Spake2P256 验证。项目声明支持 RFC 向量，本切片独立复跑 RFC 9382 的第一个 P-256 向量。使用库的曲线运算、标量归约、HKDF、HMAC 及 MAC 验证，不手写密码学原语。Ristretto255 非 RFC 9382 Appendix B 对应套件，不作为此互通候选。

候选库发布较新，未取得独立审计证据。其确定性 test-utils 仅在独立、publish=false 的测试包启用。根 Cargo.toml/Cargo.lock 不添加这些依赖。生产实现必须确认库维护、常数时间、随机源失败、秘密生命周期及依赖兼容性；相关技术检查并入普通代码审查，不要求独立自动安全审查任务。不可将原型测试通过等同于生产密码安全证明。

## 3. 可执行候选契约

角色固定 A=receiver（发起），B=sender（应答）。每次尝试使用新随机标量，不预先发布或复用 SPAKE2 share。控制面预先提供的公开 offer 只能提供版本、套件与定位所需信息；旧 QR 设计中的 offer 不能成为可重放的固定 SPAKE2 share。

原型上下文是固定顺序二进制编码，暂不冻结网络 JSON 规范化：

1. ASCII 用途域 sendmer/invitation-context/v1 加 NUL。
2. schema、suite 各两个字节大端整数，值均为 1；随后一个字节 secret mode，值 1（short code）。
3. invitation_id、attempt_id 各 16 字节。
4. expires_at_ms 为无符号 64 位大端整数。
5. receiver_id、sender_id 各 32 字节。
6. envelope_digest 为 32 字节 SHA-256 摘要。

这 171 字节作为 SPAKE2 AAD。角色身份分别为 receiver 加 NUL 和 receiver_id、sender 加 NUL 和 sender_id。当前身份字段和公开信封摘要是合成值，尚不提供真实公钥所有权证明；生产前必须定义规范化信封与指纹来源、可信比较以及尝试 ID 分配。expires_at_ms 绑定到协商，但实际截止时间仍由发送方单调时钟生命周期控制，原型不替代该检查。

样例独立编码：invitation_id 为 16 个 0x11，attempt_id 为 16 个 0x22，expires_at_ms=1790000000000，receiver_id 为 32 个 0x33，sender_id 为 32 个 0x44，envelope_digest 为 32 个 0x55。Python hashlib 与 Rust SHA-256 的预期摘要均为：

    593d8574e01dac37c8881a71118eaaf0859f290bc7b0ab9d77e8e4d998963876

口令标量候选：已规范化的口令字节（非空，最多 256 字节）输入 Argon2id v19，64 MiB 内存、3 次迭代、1 lane、64 字节输出；salt 为 ASCII sendmer/invitation-password/v1 加 NUL，再拼接 invitation_id。使用库的 P-256 wide scalar reduction，拒绝零标量。此处仅使用固定合成口令，不实现 EFF 词表、随机六词生成或文本规范化。最终参数需资源基准；生产需先执行准入、并发与内存限制，不能允许网络请求无界启动 KSF。

双方使用 OS 随机源，标准 P-256 公开 share 只接受 65 字节、0x04 前缀的无压缩 SEC1 编码，具体点合法性由库验证。A、B 必须验证对端确认 MAC 后才能取得应用密钥。实际网络应遵循先验证 cA 再返回 cB 的顺序，并处理超时、取消和过期。原型使用库的真实密码学消息，但由同一测试进程编排，不是跨进程或网络协议验收。

加密交付候选：从已确认的 Ke 使用 HKDF-SHA256，以完整上下文为 salt，info 为 sendmer/invitation-ticket-key/v1 加 NUL，扩展为 16 字节 AES-128-GCM 密钥。使用新的 OS 随机 12 字节 nonce，完整上下文作为 AEAD AAD，明文上限 4096 字节且非空。封装和解密消费一次性对象；重试不能重复交付同一能力。原型使用现有合成邀请载荷 fixture，不发送真实 Ticket；未实现双方 UI 确认、真实发送会话绑定、失败交付处理或应用层重放缓存。不要把单次密钥对象消费当作完整网络防重放证明。

## 4. 验收与后续

可复跑独立包：

    cargo test --locked --manifest-path tests/pake-prototype/Cargo.toml --test exchange
    cargo clippy --locked --manifest-path tests/pake-prototype/Cargo.toml --all-targets -- -D warnings
    cargo fmt --manifest-path tests/pake-prototype/Cargo.toml -- --check

实际 Linux x86_64 / Rust 1.99.1：9/9 通过，包含 RFC 第一个已知答案、独立上下文摘要、真实同口令及错口令交换、六类上下文修改、旧 MAC 重放、畸形 share、密文/nonce/AAD 篡改、边界大小。本轮重跑日志 SHA-256：03ed68d58944a4c55292269852e490ef1e3c13c087924a82fe63c719ea3801d5。
测试包锁定依赖；未将确定性随机工具引入 sendmer 生产构建。[PR #22](https://github.com/bruceblink/sendmer/pull/22) 已合并。
独立工作流 [47980865809](https://github.com/bruceblink/sendmer/actions/runs/47980865809)
4/4 通过，普通 CI [47980865501](https://github.com/bruceblink/sendmer/actions/runs/47980865501)
20/20 通过。当前密码学实现仍为隔离原型。

下一阶段：建立真实的邀请身份绑定和严格有限长的消息帧；以真实独立本机进程运行 sender/receiver control exchange，结合生命周期的准入、双方确认、过期、拒绝、撤销与一次性交付；最终使用真实 Ticket 完成现有 Core receive、完整性校验及清理。冻结算法和运行时边界之前不启用默认生产功能。直接 Ticket QR 是另一独立切片，不取消 PAKE。

后续有界 TCP 帧、预固定身份公钥持有证明和真实独立进程测试的候选契约见
[08-invitation-pake-control-prototype.md](08-invitation-pake-control-prototype.md)。
本文件保留 PR #22 的初始密码学范围及历史测量，不以新原型宣称生产安全性。

## 5. 依据

- RFC 9382 §§3–4、6、Appendix B：https://www.rfc-editor.org/rfc/rfc9382.html
- pakery-spake2 0.6.2：https://docs.rs/crate/pakery-spake2/0.6.2
- pakery-crypto 0.6.2：https://docs.rs/crate/pakery-crypto/0.6.2
- 既有邀请契约：[01-invitation-confirmation-design.md](01-invitation-confirmation-design.md)
