# E13.1-A9.2 v0.14.0 真实邀请资源压力与服务槽位复用

状态：独立验收候选，待准确 head 完整 CI。
基线 PR #43 的验收 head ccecec2bad984473370b60cc240c257ece9ec38c；
常规 CI 48476615240 全部 20 项成功，PAKE CI 48476615922 全部 4 项成功。
Linux GNU stable job 148913626007、macOS ARM64 stable job 148913625727
实际通过输出与缓存隔离、别名变化、终端预检以及真实故障恢复允许/拒绝；
Windows MSVC stable job 148913625871 通过目录隔离及大小写变体。
Rebase 后 main d8a51eb8928c2f739081045fa3b651610ce7d999，
Git Tree 81d1a3086115c2715fdca40b1a032e4673cfea3f 一致。
不将 A9.1 的成功等同于全部生产安全审查完成。

## 1. 本切片的边界

保留既有每服务 4 个 TCP connection、2 个 KSF 槽（128 MiB 参数预算，
不是实际 RSS 上限）、1 个准备或活动 share、单邀请 5 次/60 秒滚动
准入窗口及全服务 20 次/60 秒窗口。生产代码、协议、KSF 参数、
超时、依赖、锁文件与版本均不修改。
新增真实回环 TCP/PAKE 和生产 PreparedSender 测试，
不以直接 budget.acquire() 的模拟值代替真实工作。
所有 socket、认证线程、准备任务及终态均由测试拥有和回收；
不存在外网负载、未授权系统请求或真实用户数据。

## 2. 四项新增回归

1. 发送端联合压力：两个真实 PAKE 已产生 SenderShare，但原连接仍在等待
   ReceiverMac，各持有实际 KSF 与 connection 槽。第三个真实签名请求、
   第四个未完成帧令连接预算达到 4。第五个排队连接不得被 accept。
   第三请求因 KSF 预算拒绝，计数仍为 3 connection、2 KSF；
   已释放的 connection 槽可接收排队连接，但不额外创建认证工作。
   定向撤销第四和第一连接并 join 后只剩第二原工作；
   原第三邀请使用新真实对端成功完成双方批准，最后 owner close
   与实际 join 使全部计数归零。测试对端在测试线程生成有效 PAKE
   请求，测试客户端的 KSF 不计入被测服务预算。
2. 接收端联合压力：两个实际 receiver.connect 已发送真实 Hello 和
   ReceiverShare，等待原对端。第三个连接取得合法 offer，但因 KSF
   槽耗尽而在发送 Hello 前关闭。释放第一个实际连接后，第三邀请
   可使用同一接收 owner 重新完成实际认证和双方批准；owner close
   后等待第二个真实工作返回并核对双方计数为零。
3. 单邀请真实认证限流：连续五次有效签名和实际 sender PAKE 后放弃
   确认 MAC，等待各自真实错误及资源结算；第六个签名请求必须因
   per-invitation RateLimited 拒绝，另一邀请仍可真实认证并双方批准。
   既有 std-only 全局窗口、累计失败与时钟边界契约继续保留，
   本项不声称完成全服务全时长压力或实测 Argon2 RSS。
4. 真实 share 压力：第一实际 Core 已完成普通文件准备且原连接存活；
   第二个已完成真实认证的独立 publication 尝试准备文件，必须返回
   Capacity、无 Core Started 或其他事件。第一 Worker 仍可用；
   取消并真实 join 后 share 计数归零。第三个新真实准备工作能够
   复用槽位，再取消并 join；两次已启动 Core 各有一个 Cancelled 终态，
   双方连接/KSF 和发送 share 计数最终归零。

测试覆盖本地资源饱和、拒绝、恢复服务与有序回收，不测量吞吐、
CPU/RSS 峰值，不证明多进程或系统级 DoS 防护。
既有单 CLI 单邀请边界不因本测试改成多租户服务。

## 3. 实际验收

Sprite Linux x86_64 使用 Rust 1.91.0 与 1.99.1 独立编译和运行
原生命周期契约，分别 32/32 通过。根/候选/原型 Rustfmt、
177 文件规模门禁（600/120）、5 项门禁自测、4 个协议样本及指纹向量、
git diff --check 通过。
新增四项真实 TCP/PAKE/Core 测试尚未取得完整编译和运行结果：
本地 Cargo Clippy 在共享依赖文件系统 wait_on_buffer 阻塞，
超时退出 124。最新准确 head 的完整常规 CI、PAKE CI 与审查是合并门禁；
不以旧 head 结果或生命周期逻辑测试代替本次实际压力测试。

    cargo test --locked --features invitation --bin sendmer actual_sender_ksf_and_connection_pressure_rejects_and_recovers
    cargo test --locked --features invitation --bin sendmer actual_receiver_ksf_pressure_rejects_third_before_hello_and_recovers
    cargo test --locked --features invitation --bin sendmer real_failed_authentication_pressure_enforces_per_invitation_window
    cargo test --locked --features invitation --bin sendmer actual_prepared_worker_pressure_rejects_second_and_reuses_slot_after_join
    cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
    cargo test --locked --manifest-path adapters/invitation/Cargo.toml --features cli-candidate --all-targets

## 4. 后续门禁

本切片验收后继续 A9.3 生产弱网压力及协议剩余边界：
区分控制 TCP 与数据 QUIC 的故障、保留原绝对 deadline、签名恢复及
实际资源回收。先核查已有弱网测试并复用确定性 fixture，明确
数据平面与控制平面故障覆盖，不将回环测试当成真实跨设备网络证据。
随后 Windows 原生终端交互与发行演练；不提前冻结协议或发布。


## 5. 最终 A9.2 验收与合并（2026-12-10）

PR #44 准确 head e062189a9c66d2ac0a5d2832696b7f89c3bd18f4
的常规 CI 48479352008 20/20、PAKE CI 48479352024 4/4 全部通过。
Linux GNU stable job 148922760194、macOS ARM64 stable job 148922760038
实际四项资源压力回归均通过；完整 Windows MSVC/GNU 矩阵亦通过。
Rebase 合并 main 9a45dde88eb032d38a2e8d0cfbfaa5a2e969a4a4，
Git Tree e239945843bd244852651df2560691091ac4135a 完全一致。
A9.2 已验收并合并；继续独立控制 TCP 与数据 QUIC 弱网验收，
不宣称完整系统级 DoS 防护或实测 RSS 上限。
