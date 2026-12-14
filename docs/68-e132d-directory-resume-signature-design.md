# E13.2-D：目录恢复签名用途域与兼容性设计

状态：测试专用签名契约已完成候选及独立 main 验收（2026-12-14，第 6 节）。尚未接入生产控制协议。
基线 main `022a75bf939411c8f95dbcd46c799473aac8d97f`，
Git Tree `3e0baf1de9dee9801127b7b6f6b9c76723c4cdd1`。
[已验收 Core 证据](67-e132d-directory-core-recovery-evidence.md) ·
[核心合同](plan/02-core-contracts.md) · [目录邀请计划](plan/06-secure-invitation-extension.md)。

## 1. 安全边界与设计决定

现有单文件恢复在 identity-proof v1 用途 7/8 中绑定原摘要、双方批准帧、
已交付加密 Ticket 的摘要、序号 1，grant 额外绑定原 request 签名。
现有 receipt 用途 6 不变。目录现有交付不允许恢复请求。
目录必须拥有独立用途域、类型和后续单次授权状态，不复用单文件授权判断。
本候选只有 `#[cfg(test)]` 模块，不改变生产协议、帧编号、协商、CLI、
默认配置、依赖、签名密钥可见性及任何真实许可。

以下均是候选的精确签名消息，不是新增网络帧。
Ed25519 直接签名原始消息（不是 SHA-256 消息摘要、不是 Ed25519ph）。
验签要求严格 Ed25519、64 字节签名和原角色对应公钥。
同一身份同时作为双方、file_count 大于 entry_count、非双方有效 ALLOW、
不合规 Ticket 密文长度均拒绝构造测试绑定。
真实构造必须由已批准并交付/打开的类型化会话产生；
仅检查字节长度和签名不等于验证 AEAD、PAKE、原会话存活或本地 Core 恢复证据。

## 2. 固定编码

顺序拼接，整数为无符号大端序，所有字段固定长度；
禁止 JSON、十六进制文本和长度前缀。末尾的 NUL 是实际 0x00 字节。

| 字段 | 长度（字节） | 约束 |
| --- | ---: | --- |
| 用途域 | 39 | ASCII `sendmer/invitation-directory-resume/v1` + NUL |
| 用途 | 1 | request = 1，grant = 2 |
| Context | 171 | 原 Context.bytes()：context 用途域、schema 1、suite 1、模式 1、邀请 ID、尝试 ID、绝对期限、接收方公钥、发送方公钥、原 offer 信封摘要 |
| DirectorySummary | 99 | 原摘要编码：1,1,2；条目数、文件数、总载荷字节、清单字节（各 u64），清单 SHA-256 和 Core 根摘要（各 32） |
| 发送方批准 | 65 | ALLOW 字节 1 + 原 64 字节签名 |
| 接收方批准 | 65 | ALLOW 字节 1 + 原 64 字节签名，绑定前一批准 |
| Ticket 信封摘要 | 32 | SHA-256(原加密 Ticket nonce + ciphertext)，不同于 Context 中原 offer 信封摘要 |
| 恢复序号 | 1 | 固定 1，不可增加 |
| 原 request 签名 | 0 / 64 | 仅 grant，必须先验证 request |

request 消息共 473 字节，由原接收方签名；
grant 消息共 537 字节，由原发送方签名。双方输出的签名均为 64 字节。
不在网络发送本地缓存范围、路径、失败诊断、凭证或密钥。
签名绑定不证明接收方真实发生了空闲超时；本地可信 Core 接口负责该条件。
签名验证是无状态函数，重复验证同一签名可以成功；不得用此结果替代 Registry 单次消费。

## 3. 兼容性与后续许可审查

保留 SMI3 的既有单文件帧、用途 6/7/8、已有目录摘要及回执。
本候选不分配新帧编号，也不声称旧端点支持目录恢复。
后续必须先明确双方对目录恢复的显式 opt-in、可识别的新能力或版本协商、
不支持时失败关闭且不降级至单文件恢复、不自动重新认证或续期。
目录请求与许可须使用独立类型和明确帧/状态分派。
目录类型不得进入现有单文件恢复签名和授权分支。

后续 Registry/Worker 切片必须审查并验证：
- 原会话、原双方 ALLOW、原 Ticket、原绝对期限和角色保持不变。
- 仅一次原会话请求；接收端实际可选 Core 凭证仍须按值消费，原缓存租约重新复验。
- 原发送方 provider 槽释放后才允许再次接收；等待期间检查取消、撤销、期限及资源预算。
- 原 sender policy 和 Registry 原子状态转移先于签名许可交付；签名或写入失败不恢复许可。
- 无效签名、错误绑定、重复请求、并发竞争、拒绝、关闭和过期均失败关闭；
  不暴露原始 Ticket 或秘密，不留下后台 Worker 或资源租约。
- 保持已经交付的 bearer Ticket 无法被追溯撤回的既有边界；
  不声称签名可以撤回已经交付的能力。

上述后续条件尚未实施，不代表目录网络恢复已经开放。

## 4. 本地专项与固定向量

原型位于 [directory_resume.rs](../shared/invitation/adapter/proof/directory_resume.rs)。
独立 Python struct/hashlib/cryptography 生成与校验固定向量：
[directory-resume-vectors.py](../tests/pake-prototype/directory-resume-vectors.py)；
此脚本仅用于可复现研究，不增加项目生产依赖或 CI 安装步骤。
固定种子和合成摘要/密文仅用于测试，不能用于实际会话。

Linux Sprite，锁定依赖、离线编译执行：

    cargo test --manifest-path adapters/invitation/Cargo.toml --locked --offline --features core-transfer --lib directory_resume_ -- --nocapture

八项专项通过，0 失败：固定向量、身份/批准/摘要/会话替换、旧签名域隔离、
错误签名长度、拒绝/不合法信封、相同身份、非法文件数量及信封长度边界。
边界测试只证明签名绑定，不证明合成密文可解密。
首轮修订专项的 Sprite 工具传输中断；随后实际重新执行上述命令获得 8/8，
不把传输中断视为通过。没有测量真实目录恢复网络行为。

最终修订代码还通过独立邀请适配器 core-transfer 全部目标测试：
114 passed、0 failed、1 existing ignored；严格 Clippy（同 feature、all-targets、-D warnings）、
根与适配器 Rustfmt、224 个代码文件规模、CI 策略、发行版本约束、150 个相对文档链接、
双语 README 15 项 ToDo 状态一致性及 diff 检查通过。
首次代码规模检查使用了缺少 tree-sitter 的默认 Python，切换已有隔离环境后实际通过。
独立 Python 固定向量四项与 Rust 常量全部匹配。

### 首次跨平台 CI 阻塞与修订

原候选 `b406acf0371233453a1c723e81471fd8d13d00fc`：
[全量常规 CI 20/20](https://github.com/bruceblink/sendmer/actions/runs/49196872565)，
[全量 PAKE 3/4](https://github.com/bruceblink/sendmer/actions/runs/49196872680)。
[macOS ARM64 PAKE 作业](https://github.com/bruceblink/sendmer/actions/runs/49196872680/job/151344840528)
的独立邀请适配器 114 passed、0 failed、1 existing ignored；
后续独立 exchange 的 targeted_revocation_of_consumed_invitation_keeps_route_closed
在 revocation.rs:68 失败：一次非阻塞 poll 的 admissions 为 []，预期 [Ok(())]。
失败发生于真实撤销断言之前，不是已观察到的目录签名失败或撤销授权扩张。

测试假设有缺陷：TCP 客户端 connect 成功不保证服务端下一次非阻塞 accept 已就绪。
采用同一连接、现有单调期限内的有界轮询收集准确准入结果；不重连、不延长期限，
不丢弃意外完成记录，额外准入和错误结果仍立即失败。
同步修复同一 listener 测试组的同类即时准入假设；单端口突发测试仍要求每次恰好一项拒绝，
且整个突发共享同一等待期限，保留原 Registry、撤销、Worker 与资源结算断言。
生产 Listener、控制协议、密钥、授权和恢复逻辑未变。

Linux Sprite 锁定依赖离线执行：原失败测试首次实际通过，另连续 10 次通过；
独立 exchange 全量 83 passed、0 failed、2 existing ignored；严格 Clippy、
根及两独立工作区 Rustfmt、224 个代码文件规模、CI 策略、发行版本约束和 diff 检查通过。
首次编译的工具连接中断；回读日志确认实际编译完成且测试通过。
没有本地 macOS 环境；仍须修订候选的准确 macOS 及全量 CI 证明，不将 Linux 复验视为原平台修复验收。

## 5. 验收与后续

共享邀请测试变更适用同仓库 ci/full- 候选全量普通 CI 20 和 PAKE 4。
核对真实专项日志、旧单文件恢复及目录禁用回归、普通设计和代码审查、
准确候选 Git Tree、Rebase 与独立日常 main 8+1。
只有本候选验收后，才进入原会话单次授权、协议协商及 provider 槽结算切片。
E13.2-D 未退出，正式版本仍为 v0.14.1，不创建 Tag 或 Release。

## 6. 最终验收

[PR #78](https://github.com/bruceblink/sendmer/pull/78) 修订候选
`6be3b63b4d4498207679ffd20a66c0432441ecb5`，Git Tree
`a3720eec371c7f9d6478092d38b38e598d8c999f`。
[全量常规 20/20](https://github.com/bruceblink/sendmer/actions/runs/49208279478)、
[全量 PAKE 4/4](https://github.com/bruceblink/sendmer/actions/runs/49208279540) 通过。
五个 stable 原生作业实际执行八项签名测试、六项目录 Core 恢复、真实取消及目录恢复禁用回归。
四个 PAKE 作业均通过新增签名、原单文件恢复和目录禁用回归；
[macOS 原失败测试](https://github.com/bruceblink/sendmer/actions/runs/49208279540/job/151381716096)
实际通过，exchange 83 passed、0 failed、2 existing ignored。
首次 macOS 失败及修订保留在第 4 节，不宣称所有 TCP 时序竞争已消除。

Rebase main `b8cea5f5dbec8ba675e5a85121fde48d52028801`，
重新拉取确认 Git Tree 与准确候选一致。已合并分支不再存在于远端。
[独立日常 main 常规 8/8](https://github.com/bruceblink/sendmer/actions/runs/49210947824)、
[PAKE 1/1](https://github.com/bruceblink/sendmer/actions/runs/49210947808) 全部通过。
三个 stable 原生作业及 Linux 独立 PAKE 实际专项日志已核对；
[最终主线验收](https://github.com/bruceblink/sendmer/pull/78#issuecomment-7687490949)。
无未解决审查线程；没有独立第三方密码学审计。未开放目录网络恢复。
下一切片见 [69](69-e132d-directory-resume-authorization.md)。
