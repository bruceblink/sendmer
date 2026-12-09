# E13.1-A 单邀请定向撤销与并发会话隔离候选契约

状态：PR #31 隔离切片已完成验收并 Rebase 合并；生产撤销适配器尚未验收。
基线为 PR #30 Rebase 合并后的 main
86bb5d729b16435fb24132b3e14d0221206a8854；合并前普通 CI 48216263964 20/20、
PAKE CI 48216263882 4/4 通过。合并后 PAKE CI 48217597714 4/4 通过。
合并后普通 CI 48217597683 首次 19/20：Windows MSVC Beta job 148009319804
的持久缓存缺失范围测试观察到 3 次初始请求，预期 2 次。已触发该 Job 复跑；
现有日志不足以确定原因，不调整原测试断言。后续合并必须重新核验基线。

## 1. 范围与所有权

仅在独立测试包复用 ListenerOwner、SenderOwner、Registry、Gate、SMI3 与公开 Core API。
撤销由可信本地所有者发起，不接受来自网络的邀请 ID 或撤销命令。
Worker 保存由可信路由确定的固定 invitation_id。已有工作未 join 时，
SenderOwner 禁止登记同一 ID 的替换记录；固定路由整个所有者生命周期禁止 ID 复用。

撤销先匹配已知路由并请求 Registry 撤销，然后只向匹配的 Worker 发送 stop，
再中断这些工作拥有的控制 socket。即使已知路由的 Registry 操作返回错误，
仍停止该路由的工作、封闭路由并返回错误，不将失败伪装为成功。
未知路由或已经关闭的所有者拒绝撤销，无其他工作副作用。
路由保留原端点及 ID 作为有界墓碑，拒绝后续连接与重绑，重复撤销返回首次结果。
保留墓碑占用既有 4 个路由槽，直到整个所有者关闭，不新增无界墓碑表。
撤销不是 join；工作线程、连接槽、KSF 许可仍由原生命周期路径回收。
仍不承诺强制抢占 KSF 或发送准备阶段、固定硬关闭时限、跨进程全局撤销、
远程 Ticket 回收或已接收数据撤回。已完成的 Core 结果不得伪造为取消。

## 2. 实际验证设计

新增四项测试：

- 两个已准入控制连接：未知 ID 无副作用；只停止目标，未 join 仍占槽；
  join 后新路由使用释放槽，原另一连接继续完成；重复撤销及重绑被拒绝。
- 已一次性交付的邀请撤销后，重复连接继续被拒绝。
- Registry 已处于终态时，撤销返回失败但停止对应工作并封闭路由；
  重复操作保留失败结果。
- 两个独立接收进程在两个可信端点执行真实 PAKE、签名双方确认及 Core 接收。
  一方是原取消 fixture（2,097,165 字节）；另一方是独立正常完成 fixture
  （1,048,589 字节），两者使用既有 128 KiB/s 上传限速及各自精确文件/字节配额。
  Legacy 取消 + TM1 完成，TM1 取消 + Legacy 完成，分别验证。

并发测试等待两端的真实部分进度证据，确认两工作仍未结束。
正常完成 fixture 在首次部分进度回调中等待可信本地文件观察屏障，
父进程仅在目标撤销请求发出后释放屏障，不请求另一接收方取消。
该屏障只属于测试编排，不是生产取消或传输协议。
证明两个实际 Core 接收生命周期重叠及另一会话最终成功，
不证明释放屏障后的每个字节何时进入网络缓冲。
被撤销端要求实际可重试失败、唯一终态、未导出、持久缓存重开及未完成缺失范围；
正常端要求双方唯一 Completed 终态、实际文件字节一致、缓存清理与原连接回执。
并发接收进程各自有独立 Core 端点身份；发送方仍使用现有进程级身份策略。
不声称生产多端点身份路由、真实网络公平调度或长期负载已经验收。

## 3. Sprite 实测（2026-12-09）

环境：sendmer-shutdown-20261126，Linux x86_64，Rust 1.99.1。

- 新增定向撤销测试 4/4；重复 4/4 通过。
- 完整隔离 PAKE 专项 63 项通过、0 失败、1 项原有子进程入口 ignored。
- 两种真实并发组合均出现目标 TransferInterrupted 和非目标 Completed。
- 专项严格 Clippy、主项目及专项 Rustfmt、Rust 1.91.0 专项 Rustfmt、
  132 个文件代码规模门禁（600/120）、5 项门禁自测、4 个邀请样本与 1 个指纹向量、
  Git diff --check 通过。

日志 SHA-256：

- targeted：f1c5ea522af9967b44702ffa15a4ed7c62956c906753e18af235c128e4d08215
- repeat：4d0baf3ed141130ac12cebfab1968b552ffa6c433c7b6b857f28af9f9b2cb8cb
- full：eca5dde41b61d2fe013848ff40a396c2c6285bd88822afdd4955a7afd7d49837
- clippy：1f21aff13c3cd2ef8590e1cf37731299e7c0b42021caa331af169cbd05b2cfa7

复验：

    cargo test --locked --manifest-path tests/pake-prototype/Cargo.toml --test exchange targeted_revocation_ -- --nocapture
    cargo test --locked --manifest-path tests/pake-prototype/Cargo.toml --test exchange -- --nocapture
    cargo clippy --locked --manifest-path tests/pake-prototype/Cargo.toml --all-targets -- -D warnings

根项目源码、测试、生产依赖、锁文件、协议、公开 API 及资源配额不变。
根工作区 313 项实测属于 PR #30 基线，不能冒称本候选重跑。
当前提交的完整普通 CI、PAKE CI（含 Rust 1.91 与原生 Windows/macOS）、
基线复验和普通代码审查均为合并条件，不放宽原门禁，不发布版本。


## 4. 合并及基线复验（2026-12-09）

PR #30 的主线常规 CI 48217597683 复跑成功 20/20，PAKE CI 48217597714 4/4；
原缺失范围测试多一次请求的根因尚未确定，原测试断言保持不变。
PR #31 head 77547ef2e4351bfc9479bcb1623e51cefe2d9dd6：
常规 CI 48219109542 20/20、PAKE CI 48219109588 4/4 全部通过。
四个原生 PAKE Job 均为 63 项通过、0 失败、1 项既有子进程入口 ignored；
Windows job 148014426981 实际验证两个交叉定向撤销组合成功。
Sprite 在同一候选代码树 8d55b9f0cc227059c436cf9826dde1da2e1f9408
重新执行完整根工作区 313 项通过、0 失败、3 项既有忽略；
根严格 Clippy 和无默认特性检查通过。日志 SHA-256：

- 根测试：64742de45ccb22c7b3e193265e2565e281dab0e83bd4b16d2885ab8abc477782
- 根 Clippy：e37320e5fb0a322c60a6b26e35184cc48e7445d0619a433f6870482e04a968f8
- 无默认特性：a178c7902ac24dda0e2c0cd4cf0e47a2a6976ef30481cb4015f2f71620380d8b

普通代码审查完成，[PR #31](https://github.com/bruceblink/sendmer/pull/31)
已 Rebase 合并至 6d019536fc5f9a474f090c937a08db432c76ede2；
主线树与 Sprite 实测树一致。
合并后 PAKE CI 48220295868 4/4；常规 CI 48220297399 首次为 19/20，
Windows MSVC Nightly job 148018459530 的 sender_session_expires_after_ready_and_emits_timeout
超时。原 Job 复跑 148022887641 通过，常规工作流恢复为 20/20。
未确认底层超时原因，未修改发送过期实现、原超时或恢复断言。
后续邀请终态结算见 [16-invitation-terminal-settlement.md](16-invitation-terminal-settlement.md)。
