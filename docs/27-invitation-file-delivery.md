# E13.1-A3 v0.14.0 一次性交付、实际单文件接收与签名回执候选契约

状态：独立候选库与 Core 接缝；未冻结生产协议，未开放正式 CLI。
本轮唯一发行目标 v0.14.0，范围见 MAINLINE.md 第 0 节。
基线为 PR #41 第二个 head 1bc6b903773b29c9e417fc9f76742c8075a42c13；
其扩展 PAKE CI 48281992528 已通过，常规 CI 48281992460 在本切片开始时仍执行。
按用户指示追加独立提交，不等待旧 CI；只有最新准确 head 才可用于最终验收。

## 1. 单次实际交付

PreparedReservation.deliver 消耗原对象，持有真实 prepared worker、原控制连接、
双方确认的原摘要和原 Registry 授权。原 worker 新增容量 1 的内部命令通道，
只接收一次内部 Ticket 请求，检查原停止状态及 handle hash 与 Ticket hash 一致。
仅在受控调用确认仍有效时才序列化同一实际 SendHandle 的 Ticket；
临时明文使用 Zeroizing，原 Sender 应用密钥消耗式 seal，含失败路径。
没有公开 raw Ticket、任意宿主 Ticket 输入、第二次 seal 或第二次 provider。
旧低层独立候选接口仍不能调用实际交付；未改变现有直接 Ticket CLI。

沿用 SMI3、Envelope kind=6、Receipt kind=10。Envelope 正文为
12 字节 nonce + 1..4096 字节明文对应密文 + 16 字节 AEAD tag；
正文长度 29..4124 字节，先检查 magic/kind/范围，再分配有界缓冲并读正文。
Receipt 固定 64 字节。原摘要、签名确认及 PAKE Context 保持不变。
没有自动回退、明文日志或重复发放。停止与实际网络写入之间仍可能存在竞争；
不声称已发出的 bearer Ticket 可以召回。

## 2. 批准文件的精确接收

新增公开 crate-root ReceiveFileExpectation（32 字节根 hash 和 u64 payload size）
及 receive_expected_file(&str, ReceiveOptions, ReceiveFileExpectation, AppHandle, cancellation)。
现有 receive 入口及 ReceiveOptions/ReceiveLimits 字面量兼容，内部共享原接收流程。
新入口在联网前核验 TM1 feature、Ticket hash 与 HashSeq 格式，限制最多一个
普通文件及批准字节数；零字节使用非零上限 1 加后续精确相等检查。
不把本地文件路径、远端 receipt 或任意大小上限当作批准的精确摘要。

不完整缓存路径在正常下载 payload 前强制原 TM1 有界分类：
校验 HashSeq、collection 和 manifest 的密码学完整性、原 manifest 上限、
实际 payload mapping、根类型 File、恰好一个 manifest entry、精确 payload size。
已完整的缓存也必须在原子导出前解析并再次核对真实 manifest；
拒绝 legacy collection、目录根、错 hash 和错大小，不允许导出。
实际 payload 字节仍由原 Core 下载和导出校验；不复制 manifest、存储、恢复逻辑。
没有改变已有普通接收路径的配额和恢复语义。
新入口不是对运行中本地文件系统变化的硬防护或物理磁盘配额。

## 3. 接收、回执和停止

ReceiverReservation.receive_file 消耗原本地允许和原控制连接，
获取每服务一个 Core 操作许可（与发送准备/活动 share 同一容量）。
原 receiver 应用密钥一次性解密有界 envelope，临时明文不向调用方返回。
使用本地 ReceiveOptions（输出和缓存均由本地决定）及精确期望进入真实 Core。
一个 runtime 内保留实际 receive future，定期检查原非阻塞 socket、
owner.close 和原绝对期限；观察异常时请求 watch cancellation，再等待真实结算。
如果实际 Core 失败，返回 Core 错误而不是根据 EOF 猜测 Cancelled；
事件仍反映实际 Core 终态。不承诺硬实时取消或内部原子导出提交竞态已消除。

只有实际 Core 返回成功后，才签署 purpose 6 回执：
Context + SHA256(原摘要) + 完整 sender approval + 完整 receiver approval
+ SHA256(原 envelope 正文)。保持既有签名编码和 Ed25519 严格验证。
接收方返回 ReceivedFile{result,receipt}，明确区分实际 Core 成功与本地回执发送结果；
回执发送成功不证明发送方接受。若成功导出后发现停止、过期或回执写失败，
保留实际结果和已提交输出，不虚构 Cancelled 或删除输出。

发送方验证原回执后，在原 Registry 锁内消费同一活动 Accepted reservation 为 Used
（复用原终态消费转换；不将远端声称的 CoreOutcome 输入 Registry），
再通知唯一 worker 执行实际 close 和 join。失效/缺失/伪造回执、断连或授权停止
走原保守失败消费与 cancel/join；已撤销/过期记录不复活。
若回执验证后 provider 清理失败，已消费的授权不重开；停止优先于 worker 的
完成命令，清理实际失败关闭后续资源准入。
没有额外完成 ACK，不声称分布式原子提交或已交付 Ticket 的远程撤回。
原签名恢复许可在旧隔离原型保留，新组合路径本切片不实现第二次接收授权；
原 Core 自身的受限重试及持久缓存仍保留。

## 4. 验收范围

使用独立接收子进程（独立真实 iroh endpoint identity），父进程仅经 stdin
提供公开控制地址对应的可信 pin 与合成六词，不提供 Ticket。
实际普通/零字节文件传输、精确根和字节数拒绝、无效回执及成功后关闭导致
回执未送达，检查实际 output、完成后缓存清理、唯一 sender 终态、许可和 Used。
超长 envelope 头部拒绝。测试仅绑定回环和临时合成文件。
当前还需正式 CLI、真实网络和独立恢复/撤销组合验收及发行打包、参数审查。


## 5. Sprite 最终验收记录

现有 sendmer-shutdown-20261126 Linux x86_64，Rust 1.99.1。
最终源码实际独立库 core-transfer 80 passed、0 failed、1 ignored（仅供子进程调用的入口），
独立默认库 71 passed、0 failed、0 ignored。四项新回归覆盖六种独立进程场景
（普通文件、空文件、错误批准根、错误批准大小、伪造回执、导出完成后关闭）及超长帧头。
最终根及独立库严格 Clippy、根无默认特性检查、Rustfmt、
160 文件规模门禁（600/120）、五项门禁自测、四个邀请样本和指纹向量均通过。
首次 Clippy 的私有模块可见性、命令接收器跨 await 所有权及文档首段问题均已修正；
最终实际测试已重跑。根与独立适配器 Cargo.toml/Cargo.lock、旧 PAKE 原型源码不变。
当前未重跑完整根工作区、旧完整 PAKE 及 Rust 1.91.0 实际组合测试；
新准确 head 的 CI 和普通审查仍是合并条件。

最终日志 SHA-256：

- Core 组合：a7338ac87b9f4939687c78569a7da8faab3520fb5d2169b6e9d6c822062b2120
- 默认独立库：9e2429b964696d8aa47fec5de7fcbc2b768b4f604ffbc91853a5a1598612eeea
- Core 组合 Clippy：ac1cb6067e0309810e561d39e5284166db323f41e8ba2ac7631d62f2c4df4b05
- 根 Clippy：89fe27cba801df713b16d4bf78ca164a8989f428730b8b534ce6a8c9db7dc98f
- 根无默认特性检查：c5bdeb930cecd3d272cdc6380099542271197b680e5e0cb2e1f0241984bc6e28
- 默认独立库 Clippy：eb5a98f2ff80a66fc86d47f0c5303068ca99540cdbf773046f523902f517d874

复验：

    cargo test --locked --manifest-path adapters/invitation/Cargo.toml --features core-transfer --all-targets
    cargo test --locked --manifest-path adapters/invitation/Cargo.toml --all-targets
    cargo clippy --locked --manifest-path adapters/invitation/Cargo.toml --features core-transfer --all-targets -- -D warnings
    cargo clippy --locked --all-features --all-targets -- -D warnings

按用户指示继续推送，不等待 GitHub CI，不创建 Tag 或 Release。
