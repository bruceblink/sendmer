# E13.2-D：认证目录控制服务关闭、撤销与资源结算

状态：已验收（2026-12-13，第 5 节）。原候选已验收基线 main 6b88689bedc58beeba31df4864ef4b631181c491，
Git Tree 210ac780a1c6dc8d64783835b4f9f42b7a883532。
[阶段计划](62-e132c-exit-e132d-plan.md) · [前置验收](63-e132d-directory-cancellation.md)。

## 1. 范围

新增两个真实跨进程目录邀请测试，复用现有独立接收进程、ControlOwner、
真实 prepare_directory、双方批准、加密 Ticket、receive_directory、生产 monitor 和 Worker。
源为一个含两文件与嵌套目录的合法 TM1，文件大小 65,536 和 4,194,317 字节；
真实发送端上传限速 128 KiB/s。接收端实际进度达到 256 KiB 且尚未完成时，
检查连接/KDF 计数 (1, 0) 和 share 计数 1，写入不含秘密的临时进度标记。

- 接收方关闭：调用真实 ControlOwner.close，生产 monitor 观察本地关闭并取消、等待 Core；
  发送方观察控制连接关闭，deliver 返回 Closed。不是直接模拟网络错误。
- 发送方撤销：父进程观察真实进度标记，核对其连接/KDF/share 仍由活动操作持有，
  调用原 PublishedControl.revoke；deliver 返回 Revoked，接收方生产路径观察中断。

## 2. 验收合同与实际边界

两场景均要求接收端返回 Core 错误，收发各自同会话唯一 Cancelled 终态，
实际独立进程退出成功，双方连接/KDF/share 计数全部归零。输出父目录仅保留既有无关文件，
无不完整目标或临时目录，保留一个缓存条目；此处仅证明缓存存在，不宣称再次实测 Blob Store 范围。
PR #73 已独立验证 Core 取消后的真实持久范围。原邀请再次 revoke 分别返回 Used 与 Revoked，
不报告成功或改变终态。该检查不是新认证重放或签名恢复请求负向测试。

不修改生产授权、协议、缓存策略、超时、默认值、依赖或版本。
未覆盖物理断网、进程强杀、所有竞争时序及 provider 内部计数；不将资源预算清零解释为
所有底层系统资源已经独立观测。目录签名恢复仍未开放。

## 3. 本地验收

Linux Sprite，锁定依赖离线执行：

    cargo test --manifest-path adapters/invitation/Cargo.toml --locked --offline --features core-transfer --lib 'delivery::tests::directory_interrupt::' -- --nocapture
    cargo test --manifest-path adapters/invitation/Cargo.toml --locked --offline --features core-transfer --all-targets
    cargo clippy --manifest-path adapters/invitation/Cargo.toml --locked --offline --features core-transfer --all-targets -- -D warnings

首次两次构建触及外层期限，第三次实际编译及两个专项均通过。
完整独立适配器 105 passed、0 failed、1 existing child-only ignored；
严格 Clippy、根及独立适配器 Rustfmt、217 个代码文件规模及 diff 检查通过。
PR #73 合并后确认准确 Git Tree 一致，切换至其 main，两个专项连续三轮 6/6 通过。
没有修改测试断言或放宽安全边界以获取通过。

## 4. 候选门禁与下一步

共享邀请测试路径适用全量常规 20 个作业与全量 PAKE 4 个作业。
核对五个 native stable 目标、独立 Linux/macOS/Windows 适配器的实际新增测试日志，
审查后 Rebase；准确合并 Tree 及适用日常 main 8+1 成功后关闭切片。
下一项验证同一目录授权重复请求、恢复禁用以及失败/过期/撤销竞争边界，
再审查目录专用恢复凭证及一次性签名许可。不提前开放目录恢复，不进入 E13.2-E，
不创建 Tag 或 Release，正式版本保持 v0.14.1。

## 5. 最终验收

候选 aec35860fddb3bfc7c68ee4ba0800b83a71b9bb3，
Tree 5e6ea4b3b5a03e6153ad4f464b9470b573e62fd8；
[全量常规 CI 20/20](https://github.com/bruceblink/sendmer/actions/runs/49116724966)、
[PAKE 4/4](https://github.com/bruceblink/sendmer/actions/runs/49116725026) 首次通过。
[PR #74](https://github.com/bruceblink/sendmer/pull/74) Rebase 合并为
06c43eb8597e38ace70cdbd66a4d540849360951，Tree 与候选一致。
[独立日常 main 8/8](https://github.com/bruceblink/sendmer/actions/runs/49117695780)、
[PAKE 1/1](https://github.com/bruceblink/sendmer/actions/runs/49117695775) 首次通过。

候选五个 stable 平台实际日志均通过两项新增测试：
[Linux GNU](https://github.com/bruceblink/sendmer/actions/runs/49116724966/job/151088572549)、
[Linux ARM64 GNU](https://github.com/bruceblink/sendmer/actions/runs/49116724966/job/151088572698)、
[macOS ARM64](https://github.com/bruceblink/sendmer/actions/runs/49116724966/job/151088572568)、
[Windows GNU](https://github.com/bruceblink/sendmer/actions/runs/49116724966/job/151088572628)、
[Windows MSVC](https://github.com/bruceblink/sendmer/actions/runs/49116724966/job/151088572721)。
独立 PAKE 四项作业的新增测试亦实际通过；Linux stable/MSRV、macOS 各 105/0/1，Windows 103/0/1（Unix 专属测试不适用）。

独立 main 实际 [Linux GNU](https://github.com/bruceblink/sendmer/actions/runs/49117695780/job/151091653424)、
[macOS ARM64](https://github.com/bruceblink/sendmer/actions/runs/49117695780/job/151091653583)、
[Windows MSVC](https://github.com/bruceblink/sendmer/actions/runs/49117695780/job/151091653506)、
[独立 PAKE Linux](https://github.com/bruceblink/sendmer/actions/runs/49117695775/job/151091652976)
均执行并通过两项新增测试。保持第 2 节的证据边界；E13.2-D 不退出，继续 [65](65-e132d-directory-authorization-boundary.md)。
