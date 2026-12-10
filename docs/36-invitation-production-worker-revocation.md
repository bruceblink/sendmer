# E13.1-A7.6 v0.14.0 生产发送 Worker 定向撤销及资源结算候选

状态：待最新准确 head 验收。
基线 PR #41 head 30c9c8420b0cd7010441cfa6be345bbd1c6b651b。
该 head 常规 CI 48460611661 20/20、PAKE CI 48460611693 4/4 成功。
Linux GNU stable job 148859738746 与 macOS ARM64 stable job
148859738651 明确运行生产 Worker 首次真实超时、原 Ticket 签名恢复、
实际输出和有序 join 测试并通过；根二进制各 108 项通过、4 项子进程专用忽略。
这些证据仅属于基线。Windows 尚未执行 POSIX 专用 Worker 故障注入。

## 1. 撤销线性化修复

代码审查发现 PublishedControl.revoke 先设置 publication stop flag、
后更新 Registry。在原 Accepted 交付中，Wire 可能先观察 stop 并退出，
Authorized::drop 的 fail_handoff 有机会先将会话置为 Used，
导致本次实际撤销未能获得 Revoked 终态。此为代码路径分析，
尚未获得原缺陷发生频率的真实测量。
改为先调用原 Registry revoke_owned，再发布 stop flag；
原 Registry 锁内终态仍是授权事实来源，不改变 Grant、Ticket、Receipt、
期限、准入或资源预算。并发的原 receipt/abandon 若先取得 Registry
终态 Used，迟到 revoke 返回 Used，不再发送可能干扰已结算交付的 stop。
其他错误仍维持保守停止行为。已交付 bearer Ticket 不可远程召回，
不宣称撤销与远端提交具有分布式原子性。

新增真实 PAKE 和双方批准的 TCP 回归：
保持双方原 Wire，消费实际 Accepted authorization，再执行迟到 revoke，
断言 Used、stop flag 未设置、原 Wire 检查仍成功且连接租约仍持有，
显式释放后双方资源计数为零。该测试验证被消费授权的停止信号语义，
不是对所有竞态调度组合的穷尽证明。

## 2. 生产 Worker 定向撤销场景

复用 A7.5 已验收的真实生产 SenderControl.prepare_file、
PreparedReservation.deliver_with_resume、ReceiverReservation.receive_file_with_resume
及 Unix 独立发送/接收子进程的真实暂停/恢复 fixture。
增加 RevokeRunning 模式。保留原正常恢复场景、原生产限速与重试语义。
父进程独立重开第一次失败后的 FsStore，记录实际已验证逻辑字节。
只有第二次 Core 的真实 Progress 达到该值再增加至少 256 KiB、尚未完成时，
接收端才停在本地测试屏障；原生产发送端的本地线程调用
原 publication.revoke，不关闭整个 service owner，不替换 provider、
Ticket 或签名，也不注入任何合成 Core 错误。

发送端要求：
- 撤销前仍持有原 connection/share 各 1，KSF 为 0；
- 实际 Core Cancelled 后等待原连接租约释放，并保持 share lease 为 1；
- 在真实终态回调暂停，父进程必须观察尚未完成 Worker join；
- 释放屏障后要求 deliver_with_resume 返回 Revoked、唯一 sender Started
  与唯一 Cancelled、Registry 保持 Revoked、连接/KSF/share 归零、
  本次隔离 sender TMPDIR 清空。

接收端必须有两个 Started、两个不同 Core session 的终态。
首个实际超时为 Timeout/Transferring/retryable，第二个为真实 Cancelled
或可重试的连接/传输中断 Failed，不允许把第二次 idle Timeout 当作
撤销成功证据。禁止完成输出和成功 Receipt；实际重开最终部分缓存后
已验证字节必须严格大于第一次失败后的值且仍未完成。
父进程的文件标记只用于测试调度，不充当恢复授权或范围证据。
生产 CLI、协议参数、Cargo manifests、锁文件及原直接 Ticket 行为不变。
生产 provider 的精确 missing GET 证据仍由 A7.2-A7.4 已验收测试提供。

## 3. 本轮验收边界

Sprite Rustfmt、174 文件规模门禁（600/120）、5 项门禁自测、
4 个邀请样本及 1 个指纹向量、Git diff --check 通过。
先前针对新增 Worker fixture 的本地 Cargo Clippy 受共享缓存文件系统
I/O 等待影响，超时退出 124，没有编译诊断或新测试运行结果。
本轮撤销修复和新增生产 Worker 测试均须由最新完整 CI 重新验收。
不以 A7.5 绿灯代替本切片，不放宽门禁，不合并未验收 head、
不提前冻结协议、创建 Tag 或 Release。

    cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
    cargo test --locked --features invitation --bin sendmer invitation_resume_tests::worker:: -- --nocapture
    cargo test --locked --features invitation --bin sendmer late_revoke_of_consumed_authorization
    cargo test --locked --manifest-path adapters/invitation/Cargo.toml --features cli-candidate --all-targets

下一切片：完成 A7.6 实际验收后，收敛正式 CLI 显式恢复参数、
恢复配置和安全审查，保持默认不自动恢复。
