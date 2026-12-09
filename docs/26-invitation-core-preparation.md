# E13.1-A2 v0.14.0 Core 准备资源所有权与真实摘要绑定候选契约

状态：独立候选与 Core 接缝，尚待最新准确 head 的完整 CI 和普通设计/代码审查。
本轮唯一正式发行目标 v0.14.0，范围见 MAINLINE.md 第 0 节。
基线为未合并 PR #41 原 head 495a16fc45ffb2535b103057f6f89165839820ad，
其 PAKE CI 48277038515 已通过。常规 CI 48277038847 在本切片开始时尚未完成。
按用户指示继续开发并推送，不等待旧 CI，追加独立提交至同一 PR。
不以旧 head CI 代替新 head 验收，不放宽合并门禁。

## 1. 实际 Core 接缝

SendHandle::file_count 返回 Core 实际导入的普通 payload 文件数，
而不是源目录重新遍历计数或 HashSeq 包含的元数据条目数。
SendResult 增加内部计数字段；既有公开字段、生命周期入口及签名不变。
legacy 保持原导入路径和类型语义。
TM1 ImportedCollection 保留实际经过校验的 manifest root kind。
在启动 router 前核对该 kind 与准备阶段类型；不一致按 InvalidInput/Preparing
拒绝，并走原准备失败清理，不能把实际目录标成普通文件。
新增实际 Core 回归核验两文件及空目录的 TM1 计数，以及根类型变化拒绝。

## 2. 可信本地准备与预算

独立适配器新增非默认 core-transfer 特性，使用本地 crate-root SendHandle、
SendOptions 和 send_handle_with_events，不复制 Core 内部 Router/Store/导入逻辑。
根正常 Cargo 依赖不反向依赖适配器；两个原锁文件保持不变。
独立适配器锁文件扩展为已锁定 Core 组合图；正常密码图不启用 test-utils。
发布版组合尚需独立审查，不能引入根 crate 与独立适配器的循环依赖，
不声称 crates.io 的根包已包含邀请 CLI。

SenderControl.prepare_file 消耗真实已认证控制对象。仅接受本地选定的普通文件，
拒绝目录、符号链接、超限源、未设置显式非零 payload/import 预算和额外 ready-relative
session_lifetime；强制 TM1、最多一个文件及一个接收者。
根 hash/size/count/type 来自实际 Core handle，不由网络或调用方填入摘要。
原 Core import-memory 预算是估计并发源文件字节，不是硬 RSS；显式上限不代表对
恶意并发修改的本地文件系统实施不可变快照或操作系统磁盘配额。

每个可信 ControlOwner 最多一个准备中、活动或等待清理的 share。
资源许可在生成实际 Core worker 前取得，随唯一拥有者保留至线程和 runtime join。
与原四连接、两 KSF 工作预算独立；不把撤销或过期当作任务已完成。
不持 Registry/预算锁等待 Core I/O。

## 3. 停止、晚到 handle 与原授权

独立工作线程拥有实际 SendHandle 准备 future。等待方检查原控制 socket、
Registry 状态和原 deadline，发现停止时设置请求并 join；不使用 timeout
丢弃正在准备的 Core future。准备未结束时许可不会被复用。
若停止后返回 handle，仍由同一 worker 实际执行 SendHandle.cancel。
若已准备成功，worker 继续监测 owner.close、定向 revoke、原绝对期限和本地停止请求；
即使可信宿主正在等待确认回调，也不依赖该回调结束才取消活动 Core。
不对任意同步 Core 准备、阻塞本地回调或 OS shutdown 给出硬实时抢占保证。
实际 Core 准备失败仍使用原 Core 清理契约；其现有目录删除为尽力而为，
本切片不宣称所有磁盘残留均可检测。可观察的 cancel/join 失败关闭本 owner 的后续
资源准入；不返回新的 share。

PreparedSender 只使用实际 handle 摘要调用原双方确认流程。
PreparedReservation 保留唯一 worker、原 TCP 连接及原一次性 Authorized，
检查原状态/连接/worker，放弃或 Drop 时取消并 join。
本切片不暴露实际 handle、应用密钥或 Ticket，不接收任意调用方 Ticket。
旧低层可信宿主确认方法仍用于隔离测试；正式 CLI 必须使用受控准备路径。
准备期间观察断连；任意本地回调阻塞期间没有第二个 socket 读者，
对端断开在后续控制边界或原绝对期限处理，不宣称实时远端撤销。
没有完成回执、接收及恢复交付，不能发布正式 v0.14.0。

## 4. 验收范围

新增真实 Core 的准备/确认与摘要绑定、准备期间定向撤销后晚到 handle 取消、
已 ready Core 的 owner.close 独立停止、非法源及无界配置拒绝、
准备期间对端断开和 join 五项组合回归。
事件证据要求单次真实 Core 会话的 Started 和唯一 Cancelled 终态。
新的 CI 在原 Linux/Rust 1.91、Linux stable、Windows 和 macOS 矩阵内
增加 core-transfer 测试、严格 Clippy 与无 test-utils 特性图检查。
同一 job 的 Core 组合和旧原型复用目标目录，避免重复构建相同锁定依赖。
正式 CLI、一次性交付、实际接收及跨设备证据仍是发行前阻塞项。


## 5. Sprite 验收记录（2026-12-09）

现有 sendmer-shutdown-20261126 Linux x86_64，Rust 1.99.1：
实际 Core 定向发送端测试 9/9，独立库 core-transfer 组合测试 76/76，
包含前切片的 71 项和新增五项准备回归；均无失败。
初次独立库严格 Clippy 发现文档首段过长及测试 MutexGuard 提前释放问题，
修正仅涉及模块文档及测试断言后的显式 drop；最终独立库 core-transfer、
默认独立库及根全特性全部 target 严格 Clippy 通过。
76 项运行日志来自这两处 lint-only 修订之前，最终源码通过静态检查，
不冒称最终提交已重新执行全部测试。新准确 head CI 必须重新执行。

根及独立库 Rustfmt、Rust 1.91.0 独立库 Rustfmt、
157 文件规模门禁（600/120）、5 项规模门禁自测、4 个邀请样本及指纹向量、
actionlint 通过。默认独立库正常依赖图不链接根 sendmer；
core-transfer 正常图无 test-utils；根正常依赖图无邀请候选/Argon2/pakery。
根 Cargo.toml、Cargo.lock 及旧 PAKE 原型 manifest/lock 均不变。
独立锁文件扩展时离线 metadata 请求缺少未缓存的跨平台包 bumpalo；
实际 Linux 锁定 Core 构建及测试成功，不据此声称所有平台依赖已下载。
原独立库已锁定版本均保留。

日志 SHA-256：

- Core 定向测试：2f570fccc1855560141c254561c643fec13053cbb76385bacf8f012d693dbb9a
- 实际 Core 组合测试：b1bfc2c5d0717d7444fac90854b2fe0dcc33b0924bb070b1a533e408d993d4c4
- 最终组合 Clippy：1a1bce24e56c68e7c588258d1f746a5ab3ba4051520fa90f8ffafae611532d0a
- 最终根 Clippy：9d3bcd6272b6b438dbf70057a89d4572edb351dcfffe342d45a1401ea4f6d8d8
- 最终独立默认 Clippy：dba7b80c0796c4c338378c8e9bb474d722bec47fa54e32b1f83131dce7ed9888

复验：

    cargo test --locked --all-features --lib core::sender::tests::b::
    cargo test --locked --manifest-path adapters/invitation/Cargo.toml --features core-transfer --all-targets
    cargo clippy --locked --manifest-path adapters/invitation/Cargo.toml --features core-transfer --all-targets -- -D warnings
    cargo clippy --locked --all-features --all-targets -- -D warnings

未重跑旧完整 PAKE、完整根 workspace、Rust 1.91.0 实际 Core 组合测试，
这些以新准确 head 的跨平台 CI 为验收门禁。本次按用户指示推送后不等待 CI 结果；
不得以原 head 的成功替代新 head，不创建 Tag 或 Release。
