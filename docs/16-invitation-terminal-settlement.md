# E13.1-A 已授权邀请终态结算候选契约

状态：PR #32 隔离切片已验收并 Rebase 合并；生产邀请适配器仍未完成。
基线 PR #31 已验收并 Rebase 合并至 6d019536fc5f9a474f090c937a08db432c76ede2。
合并前常规 CI 48219109542 20/20、PAKE CI 48219109588 4/4。
合并后 PAKE CI 48220295868 4/4；常规 CI 48220297399 的 Windows MSVC Nightly
首次过期测试超时，原 Job 复跑通过（148022887641），最终 20/20。
不将复跑通过等同于底层超时根因修复。

## 1. 目标与边界

原候选在验证签名回执后关闭真实 Share，却没有调用 Registry 的 Core 完成状态转换；
因此成功会话仍留在 Accepted(active=true)。本切片补齐终态结算，
只修改隔离 PAKE 测试包及其共享生命周期测试契约，不改变生产 Core 或公开 API。

Gate 在一次性 accept 成功后持有未结算责任。pending_settlement 只表示责任，
不是 Registry 状态的副本。所有状态转换仍经过 Registry 所有者、generation、
原会话及单调时间检查。不得接受网络提供的任意 CoreOutcome。

- 验证原 SMI3 Receipt 签名成功后，调用 Registry.complete_delivery，
  复用已有 CoreOutcome::Completed，将原活动授权转入 Used。
  此处的完成证据是已认证的接收方签名回执，不代表任意不可信接收方确实写盘；
  本测试 fixture 仅在真实 Core 返回成功、验证输出后产生回执。
- 完成结算早于本地 Share 的关闭回收。后续清理错误仍按原错误路径返回，
  已消费的邀请不得重新开放。
- 已接受后的交付失败、回执缺失或签名错误，走既有 fail_handoff，保守转入 Used。
  不将控制通道断开、未验证的错误或无法判断的接收结果推断为可重试。
- Gate 正常释放或 unwind 时，若仍持有未结算责任，尝试 fail_handoff。
  Registry 已撤销、过期、被替换、缺失或拒绝时保持失败关闭；
  Drop 不伪报成功，不复活记录，不承诺进程强杀时的持久结算。
- 原完成/失败转换后不得重复结算、重新准入或通过原 Session 重试。
  迟到回执不能覆盖 Revoked 或 Expired。已 Used 的路由撤销可以失败；
  路由仍保留有界墓碑，并拒绝重绑和重入。

未改变 SMI3 帧、PAKE 认证、双方确认、一次性授权、全局准入或资源上限。
既有 CoreOutcome::RetryableFailure / Cancelled 与同一会话 retry 模型仍保留测试，
但本次不将其开放给真实控制适配器；真实同一授权会话缓存恢复需独立切片。
后续必须设计可信的失败证据、仍有效的原 Ticket、原会话独占所有权和期限；
禁止通过缺失回执、重新 PAKE、重新交付或扩大权限实现恢复。
不新增生产恢复协议、生产服务或用户界面，不将已交付 Ticket 描述为可远程撤回。

## 2. 回归设计

新增四项 PAKE 回归：

- completed_receipt_settles_used_once：结算前需接受；成功后 Used，拒绝重复结算与准入。
- abandoned_accepted_gate_consumes_handoff：释放未结算 Gate，确认原 Registry 已消费。
- late_receipt_cannot_resurrect_revoked_or_expired_invitation：两种终态优先，
  迟到的完成不得覆盖撤销或过期。
- failed_handoff_settles_registry_without_reopening_admission：实际 PAKE 与双方确认，
  注入可信交付失败，验证发送侧 Delivery、接收侧 Closed 与 Registry Used，禁止再次准入。

扩展既有真实定向撤销测试：两种 Legacy/TM1 交叉组合仍通过；
直接读取目标 Registry 的撤销操作结果，验证目标保持 Revoked，
成功会话为 Used。原已消费邀请撤销测试改为核验真正的 Used 终态，
不再将原先残留的 Accepted(active=true) 视为正确行为。
共享 Registry 原原子 accept/retry 测试改用实际完成桥接，
并增加重复完成拒绝断言，保留原同一会话 retry 与禁止重新交付断言。
未放宽任何已有传输成功、失败、缓存、配额或取消断言。

## 3. Sprite 实测（2026-12-09）

环境 sendmer-shutdown-20261126，Linux x86_64，Rust 1.99.1。
最终代码全隔离 PAKE 专项 67 项通过、0 失败、1 项原有子进程入口 ignored。
共享生命周期 Cargo 测试 26 项通过；以 Rust 1.91.0、1.99.1 分别独立
编译并实际运行共享生命周期测试（-D warnings），各 26/26。
根工作区及 PAKE 严格 Clippy 通过；主项目 Rustfmt、两套工具链专项 Rustfmt、
132 个文件代码规模门禁（600/120）、5 项门禁自测、4 个邀请样本与 1 个指纹向量、
Git diff --check 通过。

初次代码规模检查 peer.rs 为 601 行，整理注释后为 600 行，门禁保持不变。
新完成桥接初次共享生命周期编译出现未使用警告；
直接扩展原 Registry 测试调用桥接并验收重复结算拒绝，未增加忽略属性。
最终准确源码已重新执行 PAKE、共享生命周期及两套严格 Clippy。

最终日志 SHA-256：

- PAKE 测试：08fcca7f12ace8b2b5e393cd70aa973c1267385ab43e137b8fd0703ef2ff7f70
- PAKE Clippy：049a87f8740b159b05ae2c125ea4f9851efa6a34cb92ad8ae460abe0c18fca0d
- Cargo 共享生命周期：d05e67d1c900fda188dd6d4a8eac71d99f3f97914bcf00185af5806cf5e832db
- 根工作区 Clippy：3b2b511459bd13942bb5751f9e380009be0c2b5b6e2d60bd664ff547370e39d4
- Rust 1.91.0 独立生命周期：2528db6afd4151203fb6d7c768ff2b0f3ec32eae454c2209722bf2fe2ccd58e8
- Rust 1.99.1 独立生命周期：2d5ac59b95d1205cc0a6fd393459e3cd4dfb600a15997026e3d5ad313ac9dab7

复验命令：

    cargo test --locked --manifest-path tests/pake-prototype/Cargo.toml --test exchange -- --nocapture
    cargo clippy --locked --manifest-path tests/pake-prototype/Cargo.toml --all-targets -- -D warnings
    cargo test --locked --all-features --test invitation_lifecycle
    cargo clippy --locked --workspace --all-features --all-targets -- -D warnings

根工作区完整 313 项实测属于已合并 PR #31。本候选仅重跑相关共享生命周期，
不能将基线完整根测试冒称为本候选完整测试；以新 head 的完整常规 CI、原生 PAKE CI
和普通审查验收。保留基线成功证据、原超时、资源限制及失败门禁，不发布版本。


## 4. 合并验收（2026-12-09）

PR #32 最终 head 5443eae087d3a655085138084fe33c76caed6f9c 的常规 CI
48222523941 20/20、PAKE CI 48222523363 4/4 通过；Windows 原生 job 148026029581
67 项通过、0 失败、1 项既有子进程入口 ignored。
Sprite 在精确代码树 0ff7908e97277a7faf51890cda65c388bd1ac970 上追加完整根工作区
313 项通过、0 失败、3 项既有 ignored；根严格 Clippy 与无默认特性检查通过。
日志 SHA-256：

- 根测试：0a23d6d52ff8b46e3d74462ccc91965daa5cd9814f8e770fdc4ca125aa2fb6e5
- 根 Clippy：5d0d3e397d3d05fd811f3622a007cd3e7f63aacf983984a7714b9ad218500fc4
- 无默认特性：8fce3210c33eefcc932ac5878f5414dc11fb0921b0e7e60e4e4010cd5c3be5ae

普通代码审查完成，[PR #32](https://github.com/bruceblink/sendmer/pull/32)
已 Rebase 合并至 9fafab2629d684234d3b79167d445551dfa71c79；
主线树与 Sprite 实测树一致。合并后常规 CI 48223747201 20/20、
PAKE CI 48223747248 4/4 均通过。
下一切片见 [17-invitation-same-session-cache-resume.md](17-invitation-same-session-cache-resume.md)。
