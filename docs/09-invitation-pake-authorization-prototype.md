# E13.1 PAKE 邀请授权整合原型

日期：2026-12-08。状态：隔离测试契约，未进入生产构建。

## 1. 范围

基于 PR #23 的真实跨进程控制通道，复用已验证的生命周期模型与 SPAKE2 实现。
原 tests/invitation_lifecycle.rs 的状态实现提取至 tests/support/invitation_lifecycle/mod.rs，
保留原回归并新增失败交付终态测试。根测试和独立 PAKE 测试包共用同一实现，不维护两份状态机。
邀请与 peer 标识参数化：控制通道使用完整 16 字节 invitation_id、32 字节接收方公钥
与 16 字节 attempt_id 绑定已准入会话，不截短身份。原型仍仅使用测试框架预固定的身份。
根及独立包的 Cargo.toml/Cargo.lock 均不变。

发送方在 KSF/PAKE 前建立并准入共享生命周期状态。实际 SPAKE2 确认及 Ready 持有证明通过后
进入 Authenticated；认证路径失败时结算已准入尝试。发送方的可信本地决定先进入生命周期，
接收方验证发送方的签名决定，再执行自己的可信本地决定。发送方验证接收方签名后记录其决定，
在单次 accept 中检查状态及单调截止时间，然后才允许合成载荷加密交付。
拒绝、过期、撤销及错误顺序不进入交付。交付尝试一旦获得许可即消费邀请；
加密或写入失败调用 fail_handoff，将其置为不可重新接受或重试的 Used 终态。
过期后由既有检查进入 Expired 终态。发送成功只表示完成本次写入，不代表接收方解密或 Core 成功。

当前每个测试发送进程只服务一个连接和一次尝试。滚动准入窗口、累计失败和并发接受由
同一共享模型的回归测试覆盖，不宣称已实现跨连接持久邀请登记、全局 KSF 准入或真实 Core 重试。

## 2. 候选帧与批准绑定

原 PR #23 的 SMI1 是未冻结的实验契约。此切片将隔离帧魔数调整为 SMI2，防止旧六帧
流程被当作具有双方批准的流程。保留 9 字节头、4124 字节 body 上限与 30 秒绝对截止时间。
ReceiverShare(1)、SenderShare(2)、ReceiverMac(3)、SenderMac(4)、Ready(5) 与
Envelope(6) 的字段长度保持原候选定义。在 Ready 后、Envelope 前增加：

- SenderApproval(7)：1 字节决定（0 拒绝、1 同意）和 64 字节 Ed25519 签名。
- ReceiverApproval(8)：相同长度与决定规则。任何其他决定值或长度拒绝。

沿用 sendmer/invitation-identity-proof/v1 加 NUL 的用途域及固定 171 字节上下文。
两种批准用途分别为 4 和 5。两者签名均绑定 pA、pB、cA、cB、32 字节摘要和决定字节，
接收方批准额外绑定实际收到的完整 65 字节发送方批准，发送方批准不含此前批准字段。
签名验证使用既有 Ed25519 verify_strict 和预固定角色公钥。旧签名、不同角色、
不同摘要及替换前序决定无法通过该验证。

摘要只使用预先放入两个测试进程的 invitation_summary_v1.json 的精确字节 SHA-256。
样例包含 schema_version、root_kind、file_count、total_size_bytes、content_hash，
不含 Ticket 或示例 invitation_id；fixture 校验检查其字段与合成 Ticket 载荷完全对应。
这是固定测试字节，不冻结生产 JSON 规范化，也不实现加密摘要传输。
双方决定均来自测试框架为独立进程提供的本地策略，不接受网络选择本地策略。
Ready 不是用户同意；签名也不能证明真实人员完成了界面核对。
将来必须由可信本地 UI/CLI 确认实际收到的认证加密摘要，并绑定实际发送会话及内容。

## 3. 真实本机验收

复用 PR #23 的 14 个回环控制场景，新增 10 个：SenderRejected、ReceiverRejected、
SenderApproval、ReceiverApproval、ReplayApproval、MissingApproval、WrongApprovalOrder、
Expired、Revoked、FailedDelivery。每项重新启动独立 sender 和 receiver 进程，
对端拒绝必须返回对应稳定错误且不得继续交付；正常场景仅出现一个加密载荷并正确解密。
密文修改场景保留发送成功、接收拒绝的区分。
Expired 由可信本地测试策略将生命周期检查时间推进到原单调截止时间，
Revoked 由本地策略执行撤销；FailedDelivery 注入授权后的交付错误，不声称真实 OS 写入故障。
共享状态回归另外检查并发接受一次成功、失败交付不可重试及真实角色与尝试绑定。

Linux x86_64、Rust 1.99.1 实测：专项 28 项通过、1 项子进程专用入口按设计 ignored；
其中 13 项为与根包共用的生命周期回归。24 项真实回环矩阵连续重复 3/3，72 场景通过。
最终专项日志 SHA-256：637772b17566d3c64925b71eac778ea0efdaeebf42632ee1c88805a0bfc982fd。
重复日志 SHA-256：abcba4526c1e69283ebc2776751ad1d820479049f859b4f5ad735be02c17e3f0。
专项 Clippy、格式、fixture 和代码大小检查（121 文件）通过。适用原生 CI 待验收。

```bash
cargo test --locked --all-features --test invitation_lifecycle
cargo test --locked --manifest-path tests/pake-prototype/Cargo.toml --test exchange -- --nocapture
cargo clippy --locked --manifest-path tests/pake-prototype/Cargo.toml --all-targets -- -D warnings
```

## 4. 后续切片

[PR #24](https://github.com/bruceblink/sendmer/pull/24) 已合并。普通 CI 的 Rust 工具链
下载超时经单 job 重跑恢复，20/20；专项 4/4。后续 SMI3 的真实摘要、Ticket 交付和文件
传输验收见 [10-invitation-pake-live-ticket-validation.md](10-invitation-pake-live-ticket-validation.md)。
本文件保留 SMI2 合成授权的历史验收。

使用真实 sendmer sender 所有的 Ticket 替换合成载荷，接收端经本机 PAKE、双方确认及
一次性交付后调用现有 receive 接口，验证真实文件导出和持久缓存清理。
仍需完善实际邀请发现与可信公钥来源、认证加密摘要、真实操作确认、跨连接生命周期所有权、
全局资源准入、异步交付/接收终态及密钥生命周期；候选协议未冻结，不开放生产监听。
本切片不新增公开 API 或生产依赖，不修改 RoamSend，直接 Ticket QR 保持独立。
