# E13.2-D：目录重复认证拒绝与恢复禁用边界

状态：已验收（2026-12-13，第 5 节）。
[阶段计划](62-e132c-exit-e132d-plan.md) · [前置中断验证](64-e132d-directory-control-interruption.md)。

## 1. 实施范围

只增加共享邀请测试与文档，不新增目录恢复接口、签名用途、协议字段或生产配置。
复用独立接收进程、真实 TCP/PAKE、正确的可信指纹与短口令、Core 目录准备 Worker、
双方明确批准以及原加密 Ticket。测试包含两个普通文件和一个嵌套目录的合法 TM1。
测试输入与输出仅位于临时目录，不输出 Ticket 或短口令。

## 2. 验收合同

- 原目录 reservation 获得双方批准后，另一个 ControlOwner 使用同一真实邀请的正确指纹与短口令发起新认证。原发送方实际接受 TCP 连接并在 admission 阶段返回 Used；不是密码错误或监听器不存在。第二接收方观察连接关闭，连接/KDF/share 计数归零。
- 拒绝第二认证后，原 reservation 仍然 check_live 成功，发送方连接/KDF 计数为 (1, 0)，share 为 1。随后使用原 Worker 实际交付加密 Ticket。独立接收方打开真实 envelope，核对批准的目录根及摘要。
- 测试接收方不启动 Core，改为发送当前不允许的 ResumeRequest 帧（合成 64 字节正文）。发送端原 read_delivery_reply(false) 在 header 边界返回 ResumeDisabled；接收端没有收到 ResumeGrant，观察控制连接关闭。此测试证明禁用策略，而非验证合法目录恢复签名。
- 失败交付后发送端同会话唯一 Cancelled 终态，独立接收进程成功退出，原收发双方连接/KDF/share 计数归零。输出目录只保留既有无关文件，缓存目录未创建。
- 同一邀请在失败交付后仍保持监听时，再次使用新 ControlOwner、正确指纹与短口令认证，发送方返回 Used。撤销也返回 Used，不能恢复或重发授权。

现有单文件签名恢复和目录一次性授权语义保持不变。
本测试不覆盖所有并发/过期/撤销时序、同一签名帧重放、实际目录恢复缺失范围或 provider 内部槽位。
不将测试 peer 没有启动 Core 解释为对任意恶意 bearer Ticket 的远端召回保证。

## 3. 本地证据

Linux Sprite，锁定依赖离线验证：

    cargo test --manifest-path adapters/invitation/Cargo.toml --locked --offline --features core-transfer --lib directory_duplicate_auth_and_disabled_resume -- --nocapture
    cargo test --manifest-path adapters/invitation/Cargo.toml --locked --offline --features core-transfer --all-targets
    cargo clippy --manifest-path adapters/invitation/Cargo.toml --locked --offline --features core-transfer --all-targets -- -D warnings

首次构建触及外层执行期限，随后实际构建及专项测试通过。
专项初次与后续连续三轮均通过；完整独立适配器 106 passed、0 failed、1 existing child-only ignored。
严格 Clippy、根及独立适配器 Rustfmt、218 个代码文件规模和 diff 检查通过。
PR #74 已 Rebase 合并，核对原候选与合并 main Git Tree 一致后，本地候选重置基准至 06c43eb8597e38ace70cdbd66a4d540849360951。
发送端在读取恢复帧头后立即拒绝，接收端写正文可能与关闭竞争；仅允许写入成功或 Closed，仍必须由父进程确认发送端实际返回 ResumeDisabled。修订后准确代码重新通过专项、完整 106/0/1、严格 Clippy、Rustfmt 及规模检查。

## 4. 验收与后续

前置 PR #74 独立 main 常规 8/8、PAKE 1/1 已通过（见 [64](64-e132d-directory-control-interruption.md)），本地候选基于准确合并主线；
共享邀请测试适用全量常规 20 个作业和全量 PAKE 4 个作业。
核对实际平台/独立适配器测试日志、审查、Rebase 与独立日常 main 8+1。
后续先审查目录专用恢复凭证及一次性授权设计；在明确恢复资格、目录摘要绑定、
原会话身份、期限及 provider 槽位前，不删除单文件保护，不开放目录签名恢复。
正式版本保持 v0.14.1，不创建 Tag 或 Release。

## 5. 最终验收

候选 70f9c4b28d2b66290615134dae10742a1d4434c3，
Tree e7b5606f3df09e83a6749f480319b1fcc64382da；
[全量常规 CI 20/20](https://github.com/bruceblink/sendmer/actions/runs/49118414237)、
[PAKE 4/4](https://github.com/bruceblink/sendmer/actions/runs/49118414240) 首次通过。
[PR #75](https://github.com/bruceblink/sendmer/pull/75) Rebase 合并为
3c16bac96016283e07ff700636afd91bafa07c63，Tree 与候选一致。
[独立日常 main 8/8](https://github.com/bruceblink/sendmer/actions/runs/49119379860)、
[PAKE 1/1](https://github.com/bruceblink/sendmer/actions/runs/49119379863) 首次通过。

候选五个平台实际日志均确认新增专项测试通过：
[Linux GNU](https://github.com/bruceblink/sendmer/actions/runs/49118414237/job/151093919506)、
[Linux ARM64 GNU](https://github.com/bruceblink/sendmer/actions/runs/49118414237/job/151093919552)、
[macOS ARM64](https://github.com/bruceblink/sendmer/actions/runs/49118414237/job/151093919548)、
[Windows GNU](https://github.com/bruceblink/sendmer/actions/runs/49118414237/job/151093919481)、
[Windows MSVC](https://github.com/bruceblink/sendmer/actions/runs/49118414237/job/151093919517)。
独立 PAKE 四项作业实际执行专项，Linux stable/MSRV、macOS 各 106/0/1，Windows 104/0/1。

独立 main 的 [Linux GNU](https://github.com/bruceblink/sendmer/actions/runs/49119379860/job/151096938880)、
[macOS ARM64](https://github.com/bruceblink/sendmer/actions/runs/49119379860/job/151096939113)、
[Windows MSVC](https://github.com/bruceblink/sendmer/actions/runs/49119379860/job/151096939000)、
[独立 PAKE Linux](https://github.com/bruceblink/sendmer/actions/runs/49119379863/job/151096939056)
均执行并通过新增专项。保持第 2 节证据边界，继续 [66](66-e132d-directory-recovery-evidence-design.md)。
