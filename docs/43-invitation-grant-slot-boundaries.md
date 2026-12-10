# E13.1-A9.4 v0.14.0 签名恢复许可等待期间的安全边界

状态：剩余生产安全审查的实际回归候选，待最新准确 head 完整 CI。
基线为已合并 PR #46 的 main 4e1ebb7bc7b993b3231b32b3fec6b5a95c7f68af，
Git Tree 3bdaebde8101ec25915460e5bf02f6223cb0c19b。
该 PR 准确验收 head bdbcec2c4db596b46dcf043200ccf3a0d451ddb3
常规 CI 48486462656 20/20、PAKE CI 48486462724 4/4。
首次运行中两个旧平台回归失败，未修改断言或期限；
Windows MSVC nightly job 148949736010、macOS ARM64 nightly job
148949736145 在同一准确 head 的针对性复验通过。
Linux GNU stable job 148946478128 的实际独立数据平面专项通过：
25 ms/5% loss 下发送/接收分别 146/70 drops；独立四秒断网阻断
13/2 packets；恢复后数据实际转发、控制流增量 (146,73)、
实际文件、签名回执、缓存和发送资源结算均通过。
经 Rebase 合并，Git Tree 完全一致。
以上属于已验收基线，不替代本切片新增回归。

## 1. 剩余风险与约束

原一次性 ResumeRequest 签名证明请求来自已认证对端，并绑定原
Context、Summary、双方批准及加密 Envelope。签名不是对端实际 Core
失败、缓存完整性或旧 QUIC 连接已关闭的证据。
PR #46 已新增实际 provider capacity 观察与原 Worker 的等待路径；
只有原 provider actor 处理连接关闭后才报告槽位可用。
等待不能把一次签名请求当成提前释放配额的授权，不能提高
max_receivers=1、延长 deadline、重新发放 Ticket 或恢复一次性 grant。
原 Registry 是授权终态的唯一事实来源；控制 TCP、owner close、
publication revoke、原绝对 deadline 与原 Worker stop 必须继续生效。
对端取得 bearer Ticket 后仍可能发起原协议范围外的直接请求；
本切片不宣称将 Ticket 变为不可复制凭据或远程可召回权限。

## 2. 实际原 Worker 等待专项

复用既有独立接收子进程的真实 PAKE、双方明确批准与加密 Ticket，
不在同一进程共用默认 Core 端点身份。
发送实际 4 MiB+13 合成文件，使用原 64 KiB/s 上传限速，
原一次性准备 Worker、单接收连接限制与实际 checked Core。
接收端在首次真实 Progress 达到 128 KiB 且尚未完成时暂停其本地
测试事件回调，保留实际接收 future、endpoint 和原数据连接。
测试接收方故意在仍有活动 Core 时签发原合法 ResumeRequest；
生产 receiver 不执行此提前请求，也不由此产生恢复资格。
仅 cfg(test) 观察位记录原 wait_resume_slot 实际观察到 provider
capacity 不可用，父子进程通过私有文件屏障同步测试时机。
观察位没有生产参数或权限，不创建/释放资源或改变授权结果。
要求 sender connection/share 分别仍为 1，KSF 已释放；
接收端实际 Wire.peek 不得看到提前发出的 Grant。

覆盖四种分支：
- 原连接释放：接收端协作取消并等待真实首次 Core 返回，
  原 provider 释放槽位后接收方才可验证原签名 Grant。
  不执行第二 Core 或发送 Receipt；主动放弃后仍须 Used、无导出，
  原 Worker 实际 Cancelled 并 join。
- 定向撤销：在真实 busy-slot 等待内撤销原 publication；
  接收端不得读取到 Grant，发送端返回 Revoked，
  Registry 保持 Revoked，双方有序释放资源。
- 控制断开：在实际 busy-slot 等待内关闭原 TCP Wire；
  发送端必须 Closed，原一次性 authorization 不重新开放，
  原 Core 取消并结算后无导出、无第二次 Core。
- 原邀请到期：采用独立 fixture 的真实 20 秒 TTL，
  在原忙槽等待中直至原期限，不能收到 Grant；
  原 sender 返回 Timeout、Registry 保持 Expired，
  不延长实际邀请期限，双方完成有序清理。
  其余三场景使用真实 60 秒 TTL。
  这些是专项测试选择的原邀请 TTL，不是生产默认值调整。

所有场景要求唯一 sender Cancelled 终态、真实 Worker join、
sender/receiver 连接、KSF、share 计数归零且无导出。
本切片仅验证 signed request 已进入原等待路径时的安全边界；
并不声称该刻意提前请求符合生产恢复资格。
此前真实断网恢复、独立 TCP、签名/重放、路径隔离和资源压力
门禁保持不变。全矩阵真实运行仍是合并条件。

## 3. 本轮本地实际验收与剩余门禁

Rust 1.91.0 与 1.99.1 独立生命周期契约分别实际 32/32 通过。
根/独立候选/原型 Rustfmt、181 文件规模门禁（600/120）、
5 项规模门禁自测、4 个协议样本与指纹向量、Git diff --check 通过。
本地完整 Cargo Clippy 仍在共享依赖文件系统 wait_on_buffer 阻塞，
有界尝试退出 124，新增 Rust 场景尚无本地完整编译或运行结果。
需要最新准确 head 常规 CI、PAKE CI 与审查，不能使用旧 head 或
生命周期单元契约代替本切片的真实槽位等待测试。

    cargo test --locked --features invitation --bin sendmer slot_wait::
    cargo test --locked --manifest-path adapters/invitation/Cargo.toml --features core-transfer --all-targets slot_wait::
    cargo clippy --locked --workspace --all-targets --all-features -- -D warnings

本轮仅增加 cfg(test) 观察位、测试与开发文档，未改变生产控制路径、
协议、配额、密码参数、Cargo 依赖、锁文件或版本。
剩余普通生产安全审查、Windows 原生交互控制台、五目标发行演练
以及真实跨设备/其他平台独立数据弱网证据仍需明确处理。
不提前冻结协议、更新版本、创建 Tag 或 Release。


## 4. 最终 A9.4 验收与合并（2026-12-10）

PR #47 准确 head 723234a5acb632ea34449c792de7e9b15dd46d1b
常规 CI 48491715940 20/20、PAKE CI 48491715854 4/4 全部通过。
Linux GNU nightly job 148963969236、Windows MSVC nightly job
148963969344 的实际 slot_wait 三项测试（四种真实场景）通过。
Rebase 合并 main f35cefb57d2c02ddc3983eb5ae518fd26ea9bcd6，
Git Tree 9b894a27372225f2ce5b5fa1f44976397292f190 完全一致。
继续 Windows 原生控制台验收，非独立密码学认证或正式发布。
