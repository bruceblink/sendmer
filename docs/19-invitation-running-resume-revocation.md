# E13.1-A 恢复运行期间撤销及导出后结算竞争候选契约

状态：PR #35 隔离切片已完成验收并 Rebase 合并；生产适配器与内部原子提交竞争未验收。
基线为 PR #34 已验收并 Rebase 合并的 main
9bf7bcb689580ee94bed0440eb4eb55201daae90；合并前常规 CI 48231578601 20/20、
PAKE CI 48231578521 4/4，合并后常规 CI 48232655639 20/20、PAKE CI 48232655768 4/4。

## 1. 范围及取消边界

复用原签名 ResumeGrant、原一次性 Ticket、原 Share、原控制连接及 Core 公开接口。
不改变原批准摘要、精确配额、文件长度、限速或原绝对截止时间。
不新增控制帧或生产依赖，不改变生产 Core、公开 API、锁文件及原子导出实现。

第一次 Core 接收仍由可信本地部分进度触发主动取消，并保留原恢复资格证据。
第二次 Core 调用独占使用原 Wire。控制监测 future 每次非阻塞检查原连接：
观察 EOF、异常或意外输入时返回原 Fault；空闲连接继续监测，等待片为 25 ms。
该 future 与实际 Core future 及原截止时间位于同一 select，没有后台分离任务，
第二次 Core 运行期间没有其他控制帧读取或写入。25 ms 是检查等待片，不是取消延迟上限。
控制丢失或期限到达时请求原 watch 协作取消，随后等待实际 Core future 返回。
不得直接丢弃正在 cleanup 的 future，也不保证在同步 I/O 或 Core 不可抢占阶段立即取消。

控制中断原因和实际 Core 返回值分别记录。实际结果优先于同时就绪的控制异常；
已经完成的 Core 仍必须验证 Completed、不同 Core session ID、准确文件输出与缓存清理。
控制中断不能把已经完成的 Core 伪造成 Cancelled，不能删除已成功导出的文件。
完成后在签发原回执前再次检查原控制连接；若已关闭则拒绝回执。
期限中断仍是该控制操作的超时失败边界，不能据此授权新一次恢复。
对于运行中中断的验证，要求真实 Cancelled（对应已观察 Closed 的取消请求）或实际
可重试传输失败，排除本地看门狗超时、缺失或不匹配终态及未验证成功。

## 2. 真实回归及终态竞争

保留 PR #34 的正常恢复、许可前撤销、已验证许可后且未开始第二次 Core 的撤销。
新增两项真实回归，各覆盖 Legacy Collection 与 TM1：

- 第二次 Core 已产生超出第一次已验证 collection 缓存至少 128 KiB 的部分进度时，
  可信本地测试父进程定向撤销原邀请，关闭并 join 原发送工作。要求第二次接收
  的实际返回与合法终态一致（协作取消或可重试传输失败），无最终输出，
  缓存未被占用、FsStore 可以重开、仍有缺失范围，且已验证字节比第一次更多。
  Registry 必须保持 Revoked，拒绝重复连接或交付。
- 第二次 Core 已返回 Completed、完整导出已通过字节与缓存清理检查后，
  在发送原签名 Receipt 之前通过可信本地观察屏障暂停。
  父进程撤销并 join 原发送工作，再释放屏障。接收方拒绝回执并保留实际成功输出，
  原发送方终态为 Cancelled，Registry 保持 Revoked，禁止重新交付。
  这证明的是导出完成与原邀请结算之间的真实边界，不是文件系统 rename 内部的竞争测试。

另增两个独立控制监测回归：真实 TCP 半关闭触发协作取消并等待模拟资源的实际结算；
完成 future 与控制 EOF 同时就绪时保留完成结果，随后原 Wire 检查仍拒绝关闭连接。
共享 Registry 回归分别验证完成先于撤销、撤销先于完成以及并发竞争，
已发放恢复许可的原会话只能得到 Used 或 Revoked 其中一个终态，
迟到完成或新的许可不能恢复终态。没有修改 Registry 状态转换实现。

上述本地标记只属于合成 fixture 测试证据，不作为生产授权或取消信号。
不能据此证明网络在途数据消失、所有 OS 调度/最终提交内部竞争已穷尽、
远程 Ticket 可撤回、真实用户确认、实际 provider 精确缺失请求或生产 E13.1 验收。
后续须独立评估真正生产适配器的控制传输生命周期、资源预算及最终提交边界。

## 3. Sprite 实测（2026-12-09）

环境：sendmer-shutdown-20261126，Linux x86_64，Rust 1.99.1。
初轮五项真实恢复测试 5/5，两个独立控制监测测试 2/2，完整 PAKE 80 项通过。
初轮严格 Clippy 发现 collapsible_if；按门禁整理条件，未添加忽略属性。
最终源码重新执行完整 PAKE 80 项通过、0 失败、1 项原有子进程入口 ignored；
五项真实恢复测试复验 5/5（十个 Legacy/TM1 场景），共享生命周期 Cargo 29/29，
根和 PAKE 严格 Clippy、主项目及专项 Rustfmt、Rust 1.91.0 专项 Rustfmt、
135 文件代码规模门禁（600/120）、5 项门禁自测、4 个邀请样本和 1 个指纹向量、
Git diff --check 均通过。共享生命周期源码在 Clippy 修正前后不变，
Rust 1.91.0 及 1.99.1 独立 -D warnings 编译与实际测试各 29/29。
真实运行中中断断言接受合法 Cancelled 或可重试 Failed 两类，日志不单独枚举
每个临时 fixture 的实际分类或字节数，不将通过结果扩展为未采集的量化证据。

最终日志 SHA-256：

- 完整 PAKE：757dc66f30073e5a1e61542a4e4d12a538b60b41d49d96594d355281f1cac643
- 真实恢复复验：4180cfb9b678477b31249a3a106953752a75b9992d76286816cb47e01d26828c
- PAKE Clippy：f911674cde437144f263a866aced8c572f01c78281395483a2f0bb7ea5119e1b
- Cargo 生命周期：f37e15884ef5af2c125eb8d764d2667204e8422cc9d9e2f179f3cb5b9c20fb5d
- 根 Clippy：014a81017c3f5460982f1f9d6637250018fa58ce8ffbb61e9385aad15ee1658a
- Rust 1.91.0 独立生命周期：9d449855db389c08e2bc6587c46a8b5cf4f9f77839c6a90c94979645279e2d0c
- Rust 1.99.1 独立生命周期：22ec17a28b59fcf5043d645bc52642712da74cc203c6c05a8fd3d1ca646d9f51

复验命令：

    cargo test --locked --manifest-path tests/pake-prototype/Cargo.toml --test exchange same_session_resume_ -- --nocapture
    cargo test --locked --manifest-path tests/pake-prototype/Cargo.toml --test exchange
    cargo clippy --locked --manifest-path tests/pake-prototype/Cargo.toml --all-targets -- -D warnings
    cargo test --locked --all-features --test invitation_lifecycle
    cargo clippy --locked --workspace --all-features --all-targets -- -D warnings

完整根工作区 315 项通过属于已合并 PR #34 的精确基线。
当前候选只重新执行相关根生命周期及根 Clippy，不冒称完整根测试重跑。
当前候选准确提交的完整常规 CI、原生 PAKE CI（含 Rust 1.91、macOS、Windows）、
普通代码审查及无未解决实质性问题为合并门禁。不放宽门禁，不发布版本。


## 4. 合并验收（2026-12-09）

最终候选 head 9ef182c9a02f8d3cde407ed42d34bc9ccbc59324 的常规 CI
48235952037 20/20、PAKE CI 48235952128 4/4 通过。
四个原生 PAKE Job 均为 80 项通过、0 失败、1 项原有子进程入口 ignored；
实际第二次接收运行中撤销、完整导出后回执前撤销以及 Registry 完成/撤销竞争均通过。
Sprite 精确代码树 ba82faac085db1249c0fb9ebb4531a098b580c36 与远端候选一致；
普通代码审查完成，[PR #35](https://github.com/bruceblink/sendmer/pull/35)
已 Rebase 合并至 40f4021d95d3ae569979bd98a6aca1428cd8a057。
合并后主线树与 Sprite 实测树一致，常规 CI 48239284332 20/20、
PAKE CI 48239284279 4/4 均通过。

完整根工作区验收依据当前候选 CI，而非新 Sprite 完整根测试。
下一切片见 [20-invitation-adapter-transition.md](20-invitation-adapter-transition.md)。
