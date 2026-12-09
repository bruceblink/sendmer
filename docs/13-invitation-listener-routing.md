# E13.1-A 有界本地监听与可信邀请路由候选契约

状态：PR #29 隔离测试候选已完成验收并 Rebase 合并；生产监听器仍未完成。原基线为 PR #28 Rebase 合并后的主线
f9d580ced3ff7888e86b1276de9b65352bd65389。基线验收见
[12-invitation-sender-workers.md](12-invitation-sender-workers.md)。

## 1. 适用范围

复用 SenderOwner、Registry、Gate、既有 PAKE 和 SMI3 控制协议，不增加生产入口、依赖或线协议。
单个测试进程中由 ListenerOwner 持有多个 TcpListener 和唯一 SenderOwner。

可信本地测试入口提供完整 Context 与相符的发送签名密钥。
每个路由绑定独立 IPv4 回环端口，由接受连接的端点选定预配 Context。
未知端点没有对应的应用路由。网络连接不能登记邀请、修改 Context、指定新密钥或改变配额。
端点选择不等于身份认证；仍必须通过现有签名上下文、PAKE、双方批准及一次性授权门禁。
本候选的静态测试 Context 不是生产环境的每次尝试身份分发机制。

## 2. 有界所有权

候选监听端点上限为 4，不改变原 Registry 64 个邀请记录上限。
所有端点共享原有连接槽限制（最大 4）及 KSF 预算（128 MiB，每个许可预留 64 MiB）。
注册前检查端点容量、重复邀请与签名密钥绑定；绑定或注册失败不保留监听端点。

每次 poll 先检查已完成工作并 join，仅在 join 后回收连接槽。
每个已注册端点每轮最多 accept 一次，接受后的 socket 立即交给既有 SenderOwner，
或因独立连接容量、Registry 准入和身份等条件拒绝。不会建立用户态等待队列。
每轮返回有界的准入结果和已 join 结果；不累积历史连接或结果。
非阻塞 accept 的 WouldBlock、Interrupted 交由下一轮处理，不进行无界内部重试。
实际控制 I/O 保留原 30 秒绝对截止时间，不延长 KSF 或 Core 的现有执行预算。
固定轮询顺序不构成公平调度承诺；未保证 OS accept backlog 或 SYN 防护。

关闭先释放全部监听端点，再关闭 Registry、shutdown 全部受管 socket 并 join。
取消控制 I/O 不代表可抢占 KSF 或已授权 Core，不撤销已经交付的 bearer Ticket。

## 3. 验收与限制

新增四项真实 TCP 回环回归，分别覆盖：

- 可信路由数量、重复登记、错误签名密钥及关闭后禁止登记；
- 有界 accept、短突发连接拒绝、无等待队列以及 join 后连接槽回收；
- 多端点共享 KSF 预算、关闭时撤销、连接中断及全部工作 join；
- 错误端点的固定签名上下文拒绝、两个端点实际并发 PAKE、
  合成载荷交付和回执、一次性授权后的重复连接拒绝。

复用原有真实 Legacy/TM1 Ticket、恢复与密码学回归。
监听器新增场景仅使用合成载荷，不宣称并发真实 Core 传输已验收。
未执行物理网络洪泛、内核连接队列测量、进程 RSS、吞吐、真实用户确认或生产取消联动。
生产发现、单端点多路复用及可信邀请上下文分发仍须独立设计和验收。

复验命令：

    cargo test --locked --manifest-path tests/pake-prototype/Cargo.toml --test exchange listener_
    cargo test --locked --manifest-path tests/pake-prototype/Cargo.toml --test exchange
    cargo clippy --locked --manifest-path tests/pake-prototype/Cargo.toml --all-targets -- -D warnings

2026-12-09 Sprite sendmer-shutdown-20261126，Linux x86_64 / Rust 1.99.1 实测：
新增监听器 4/4（0.61 秒），完整 PAKE 专项 54 项通过、0 失败、1 项原有子进程入口
ignored（9.64 秒）；专项严格 Clippy、主项目及专项 Rustfmt、Rust 1.91.0 专项格式检查、
代码规模门禁（129 文件，600/120 限制）、5 项门禁自测、4 个邀请样本与 1 个指纹向量、
Git diff --check 均通过。日志 SHA-256：

- 新增监听器测试：3df17bb0dc85b002b53140ff06db6944c2acb5a7a3ae56493775f46915dd5af1。
- 完整 PAKE 专项：25b1ae4906eb14ac2dbec1cee9eaff682de81a4c7ff838ba858e4b11bb5a16e6。
- 专项 Clippy：4270276384c588f6c835991bee4d4c510b4a1177d1667edee15fb36410ceb628。

计时为测试框架本次报告的运行时间，不是性能基准。根项目源码、测试、依赖和锁文件不变；
根工作区 313 项通过属于 PR #28 基线实测，不冒称本候选重新执行。
原候选 head 8ca6b9099e047e93a4b7ceb19ad7ba83bffb3d34 的
[常规 CI](https://github.com/bruceblink/sendmer/actions/runs/48204816314) 20/20、
[PAKE CI](https://github.com/bruceblink/sendmer/actions/runs/48204816082) 4/4 通过，
普通代码审查完成。[PR #29](https://github.com/bruceblink/sendmer/pull/29) 已 Rebase 合并至
82e321b58db0f5fc14d0fe93daa37328212cc28f，主线代码树与 Sprite 实测树相同。
合并后[常规 CI](https://github.com/bruceblink/sendmer/actions/runs/48206397366) 20/20、
[PAKE CI](https://github.com/bruceblink/sendmer/actions/runs/48206397358) 4/4 通过。
后续已授权真实 Core 会话取消联动见
[14-invitation-core-cancellation.md](14-invitation-core-cancellation.md)。
