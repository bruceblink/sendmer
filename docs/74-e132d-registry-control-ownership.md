# E13.2-D：真实 Registry 会话所有权与撤销控制测试原型

状态：测试专用原型已通过候选及独立主线验收，2026-12-15。生产目录网络恢复仍禁用。
基线 main：`78827f2da9d26bbf9c6dad16045b0f5d3b7e48b8`，
Git Tree：`f11f59979be87ac932a9350df5cdf838d6f47cd3`。
[原控制连接](73-e132d-live-control-lifecycle.md) ·
[认证能力绑定](72-e132d-authenticated-capability-binding.md) ·
[Core 恢复证据](67-e132d-directory-core-recovery-evidence.md)。

## 1. 所有权及边界

复用原 Registry、Publication、Permit、Session 和 Wire，不新增生产接口。
测试 publisher 持有原 Registry publication、签名身份、短口令、listener 和绝对期限。
发送方验证实际 hello 和已签名 receiver share 后，按原 publication 及
已验证 receiver/attempt 身份准入；在 KSF 前取得真实 Permit，实际握手
各边界检查其 pending 状态，验证 Ready 签名后才 finish 为 Verified。
失败由 Permit Drop 结算，不能将未认证连接当作 Session。
真实 Registry Session 和原 Context 字节由同一个测试所有者持有。
接收端不持有、更不能直接操作发送端 Registry。

在摘要、发送方批准、已验签接收方批准和 Ticket 信封写入前后检查原 Registry。
先对双方批准执行原 confirm，再 accept；接收方拒绝时不得交付 Ticket。
能力 offer/reply 使用原 Wire，在写入/读取和验签前后检查 accepted Session。
只要 Registry 撤销或过期，即使 socket 仍可通信，也不产生有效发送方能力状态。
原单调期限不续期。已接受 Session 的所有者 Drop 调用 fail_handoff；
未接受所有者 Drop 撤销原 publication。这里没有实际成功传输，不构造成功结算或 grant。

## 2. 新增六项真实 TCP/PAKE 回归

- 原 Session 和精确 Context 绑定；另一实际认证上下文或另一 Registry 拒绝；
  同一次 publication 不得重复准入；双方连接/KSF 计数在 Drop 后归零。
- 初始 Registry 检查之后、合法签名 reply 之前仅撤销 Registry，后置检查拒绝，
  不依赖 socket 停止来证明撤销。
- 部分 reply 已写入，初始 Registry 检查与后续有界读取之间撤销并停止 Wire；
  worker 结束后发送端归还连接，接收端保留自身所有权至 Drop。
- 使用 Registry 精确原期限采样验证过期，无需等待墙钟；实际 socket 尚存活，
  新能力 offer 仍拒绝；不能借 socket 延长原 Registry 期限。
- 接收方拒绝导致原 Registry 拒绝 accept，双方没有可交付 Ticket 状态。
- PAKE 中断：实际 Permit 占用 Registry 内存准入容量直至 worker 结算；
  额外 publication 的准入由 Busy 变为可用，连接和 KSF 计数归零；
  未认证失败按原 Registry 合同允许再次准入，不是已接受会话的恢复 grant。

测试使用同步 channel 建立撤销与 reply 之间的因果顺序，
不把已通过检查等同于证明线程已经进入操作系统读取调用。
期限测试注入精确单调时间采样，不能替代实际生产过期集成验收。

## 3. 验收与后续

Linux Sprite 锁定依赖离线验证：无默认 feature 全目标 116 passed、
0 failed、0 ignored；core-transfer 全目标 151 passed、0 failed、
1 existing ignored。两种配置严格 Clippy 均通过。
六项新增测试均在两种配置执行。core-transfer Clippy 通讯中断后，
回读实际结束日志确认完成。

候选使用同仓库 ci/full- 分支，常规 20、PAKE 4 均必须成功，
Rebase 后独立 main 常规 8 和 PAKE 1 必须成功。
此切片只绑定测试中的真实 Registry Session；没有实际 provider 槽、
Worker 严格结算、生产恢复 grant、真实 Core 缺失范围请求，也没有
生产 SMI4 入口。下一切片先验证原 provider 槽和 Worker/控制结算，
再审查单次 grant 的真实 Core 证据消费及失败/撤销/过期竞争。
不进入 E13.2-E，不创建 Tag 或 Release。


## 4. 独立主线验收

PR #84 已完成 Rebase 合并，main 提交
`2e723afa0183d717c7212cbc98636814dd7502e2`，
Git Tree `535f9ae85527ca5c96525d42f34c3e24d45d1cc0` 与候选完全一致。
[常规候选 20/20](https://github.com/bruceblink/sendmer/actions/runs/49421393081)、
[PAKE 候选 4/4](https://github.com/bruceblink/sendmer/actions/runs/49421393158)、
[独立 main 8/8](https://github.com/bruceblink/sendmer/actions/runs/49432954126)、
[独立 main PAKE 1/1](https://github.com/bruceblink/sendmer/actions/runs/49432954156)；
三平台 native stable 及独立 PAKE 实际日志核验六项原 Registry 测试和既有边界。
远端候选分支已自动删除。
下一候选：[75](75-e132d-worker-provider-slot.md)。
