# E13.1-A 有界发送工作所有者候选契约

状态：隔离原型候选，尚待当前提交完整 CI。基线为 PR #27 合并后的主线
cdb27a8428ceb501efb403d99749b53000630415；常规 CI 20/20、PAKE CI 4/4 通过。

## 1. 实现范围

复用现有 Registry、Gate、PAKE、SMI3 帧和真实 Ticket 测试。
发送方测试进程由唯一 SenderOwner 持有注册表、已准入 TCP socket 的取消句柄和 JoinHandle。
可信本地 fixture 负责登记邀请、指定每个连接的完整 Context 与密钥；不接受来自网络的邀请登记或身份路由。

连接槽采用候选上限 4，与 Registry 的认证工作槽和 128 MiB KSF 预留独立。
不更改现有 64 个邀请、20 次/60 秒全局准入、单邀请频率、认证失败次数、TTL 或 KSF 参数。
连接槽已满、关闭、过期 deadline、非 IPv4 回环或错误发送密钥均在启动工作之前拒绝。
通过连接检查后才从共享 Registry 获取 Gate 许可；许可随线程移动，线程启动失败时自动 Drop。

## 2. 生命周期

连接占用从成功启动工作开始，到 owner 取得 join 结果结束；即使工作已经返回，
尚未 join 也不复用连接槽。owner 的独占可变借用阻止 join 期间并行准入。
控制协议的既有绝对 deadline 不延长。工作结束时关闭写端，owner 的取消 socket 在 join 后释放。

关闭先禁止新连接并关闭 Registry，再 shutdown 所有受管 socket，最后 join 每个工作。
即使关闭 Registry 失败也执行 socket 中断和 join。失败结算、撤销与许可释放沿用现有 Registry。
控制 I/O 中断不是强制终止 Argon2id，也不是对已交付 bearer Ticket 的撤回。
本原型采用阻塞 join，不宣称可抢占 KSF、可硬中断 Core、或拥有固定关闭延迟上限。
Drop 仅作为最后资源保护，正常路径读取工作返回值；panic 转为失败，不当成成功。

## 3. 验收

新增真实 IPv4 回环测试：
- 连接上限为 1 时，即使 KSF 仍有空闲预算也拒绝第二个连接；真实读超时并 join 后可重用连接槽。
- 上限为 4 时，两个已准入且未完成的认证耗尽 128 MiB 预留，第三个连接不得启动工作。
- 对两个仍保持远端 socket 的阻塞工作执行关闭，检查撤销、join、EOF 和禁止后续登记/准入。
- 两个不同邀请使用同一 owner 同时执行实际 PAKE 与双方确认、合成载荷和回执；
  两个连接成功结束并 join，已使用邀请不得通过新 attempt 再次准入。
- 保留现有独立进程矩阵、真实 Legacy/TM1 Ticket 交付与 Core 恢复回归。

```bash
cargo test --locked --manifest-path tests/pake-prototype/Cargo.toml --test exchange sender_owner_
cargo test --locked --manifest-path tests/pake-prototype/Cargo.toml --test exchange -- --nocapture
cargo test --locked --workspace --all-features
cargo clippy --locked --manifest-path tests/pake-prototype/Cargo.toml --all-targets -- -D warnings
```

原候选由 GitHub 工具构造，初始 PAKE CI 因 Rustfmt 格式检查失败。
2026-12-09 在 Sprite sendmer-shutdown-20261126 的独立工作目录使用 Linux x86_64、
Rust 1.99.1 完成三个文件的纯格式修正，三个新增真实 TCP 回环测试全部通过；
完整 PAKE 专项 50 项通过、0 失败、1 项原有子进程入口 ignored；
PAKE 严格 Clippy、主项目与 PAKE 格式检查、Rust 1.91.0 专项格式检查及 Git diff --check 通过。
PAKE 测试日志 SHA-256：`0e8a8623965ccadc897acbece4568580d35badb490a3baf8a7dc3f7321701462`；
专项 Clippy 日志 SHA-256：`6b429f45a71001557901fab1da8025a3022464b8657adaebaeadb9d4c5c932ac`。
本地完整工作区验收、Rust 1.91 原生编译、其他平台和资源测量不计入上述通过记录。
必须以准确修正后 head 的普通 CI、PAKE CI 和代码审查完成合并验收。

## 4. 边界与下一步

owner 管理的是调用者已建立的连接，不是独立生产监听器；内核 accept backlog、连接洪泛和可信邀请路由
仍未验收。当前候选只运行受控 IPv4 回环 fixture，未测量真实 RSS、吞吐和关闭延迟。
真实 Core 授权会话取消、生产参数、用户确认和 CLI 仍须独立开发。不得修改生产 Core、
协议、依赖锁文件、客户端或发布版本。
