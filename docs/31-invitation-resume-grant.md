# E13.1-A7.1 v0.14.0 正式适配器一次性签名恢复许可

状态：独立候选切片。基线为 PR #41 第六个 head
4ed834eb99710c25fa4fdb9a01381cfb645e2def。
本切片不启用正式 CLI 自动恢复，不冻结生产协议或发布版本。

## 1. 实际发送端边界

延续原隔离原型的 SMI3 kind 11 ResumeRequest、kind 12 ResumeGrant，
两者正文均为 64 字节 Ed25519 签名；固定长度在读取正文之前检查。
保留原一次性加密 Envelope（kind 6）和签名 Receipt（kind 10）。
发送方 deliver() 的默认路径仍只接受 Receipt。
受信任本地调用方明确选择 deliver_with_resume() 时，原已批准交付
才允许在原控制连接上收到一次 ResumeRequest 或直接 Receipt。
这不是对远端 Core 失败、缓存状态或用户意愿的证明。

Request purpose=7，Grant purpose=8；沿用原 proof domain 和 Context 编码。
签名绑定原 Context、原摘要 SHA-256、双方完整签名确认帧、
原 Envelope SHA-256 和固定恢复序号 1，Grant 另绑定完整 Request 签名。
使用原 receiver/sender 身份及 verify_strict。原 receipt purpose=6 保持。
不输出 Ticket、密钥或任意签名服务，不重新执行 PAKE，不再交付 Envelope。

原活跃 Accepted reservation 在 Registry 同一锁内消费一次恢复许可，
沿用 owner、generation、session、单调时间、终态检查及撤销竞争规则。
不接受远端声明为 CoreOutcome，不改变 active 标记，不启用旧 retry 迁移。
签名生成、控制写入或后续传输失败均不能返还许可。
发送方验证原 Request 后原子消费 Registry 许可，再签发 Grant。
发放前后核对原 Worker、控制连接和 Registry 生存状态；
已观察的 EOF 或意外帧阻止发放。Grant 后只允许原 Receipt，
重复 Request 拒绝，不重新开放任何资源。原 provider、控制连接、
Share lease、Ticket 及绝对截止时间保持。

撤销先于消费则拒绝许可；消费先于撤销仍可能产生在途签名。
不能保证撤销与远端最终导出构成分布式原子事务，不能召回已交付 bearer Ticket。
已关闭/过期/撤销的授权不得复活，失败继续沿用原保守终态与真实 join。
不延长现有期限，不改变旧直接 Ticket、TM1 精确配额、缓存、限速或取消语义。

## 2. 接收端与下一切片

本切片的接收端签名及验证入口仅在 cfg(test) 下编译，
用于真实发送端和协议负向回归。正式 sendmer invite 的发送/接收路径
仍使用原 deliver()/receive_file()，没有新的用户 CLI 参数。
真实子进程 fixture 在首次 checked Core receive 前验证 Grant，
随后使用原 Ticket 完成一次实际文件交付及 Receipt；
该测试不是已经发生失败后的恢复，也不是第二次 Core 调用。

A7.2 必须接入受信任本地选择、第一次 Core 的真实返回及合法终态、
实际可重开且有缺失范围的持久缓存、原 session/summary/配额及剩余期限；
明确 cleanup 失败、取消与不可重试错误如何关闭恢复资格。
只有原 Grant 验证通过才允许同一原 Ticket 的第二次 checked Core。
验证许可前/后撤销、第二次实际运行期间撤销、导出与回执竞争。
不要根据远端声明、控制 socket 未关闭、快照摘要或进度计数推断恢复资格。
完成真实闭环之前不增加公开 CLI 开关或自动重试。

## 3. 验收边界

新增实际双方 PAKE、原摘要及确认、有效 grant、跨邀请/伪造请求、
错误 grant/角色、一次性消费及撤销前后终态测试。
真实独立接收子进程验证 Grant 后原文件交付及签名 Receipt，
拒绝重复请求、伪造签名和未启用本地恢复策略的请求。
保持原一性交付、错误批准根/字节数、伪造/未送达 Receipt 回归。

本轮 Rust 依赖及锁文件不变。独立 PAKE fixture 仅声明共享 lifecycle
的 invitation 特性名以维持 Cargo check-cfg，不启用新的默认依赖。
原生跨平台和完整最新 head CI 仍为合并门禁。

## 4. Windows 恢复范围 CI 诊断

基线常规 CI 48323874754 为 19/20，Windows GNU beta 的 job
148373511439 在既有 recovery_ranges::persistent_receive_cache_proves_actual_missing_range_request
失败，初始 provider request 实际 3、断言期望 2。此前 Windows MSVC stable
也曾出现同一计数失败，中间一次完整 CI 通过。
基线扩展 PAKE CI 48323874745 通过。当前不能证明额外请求属于 metadata
还是 payload 重试，也不把间歇复验成功视为故障修复。

独立测试诊断变更保留严格的初始 2/总计 4 请求、实际 missing ranges、
已完整子 blob 排除、payload 计数、输出校验和缓存清理门禁。
失败时只记录请求序号、已知 metadata/其他 data/不同 root 类型、
各 fixture blob 逻辑请求字节、完成计数和 aborted 标记；
初始合成接收者 stderr 写入临时文件，失败时仅统计固定重试消息，
不打印原始错误链、地址、哈希或 Ticket。未调整重试、超时、生产配额或断言。

## 5. 本轮实际验收状态（2026-12-10）

Sprite Linux x86_64 / Rust 1.99.1。根共享生命周期 std-only 契约
通过 rustc --edition=2024 -D warnings --test 实际编译及执行，32/32；
三处 workspace Rustfmt、168 文件代码规模门禁（600/120）、5 项门禁自测、
4 个邀请样本及指纹向量、Git diff --check 通过。
根 Cargo Clippy 首先阻塞于 registry 缓存及增量编译文件的 I/O，
随后停止该轮验证；移除 incremental 并按 A6 已通过的锁定编译产物
尝试直接编译器检查，仍出现文件读取等待，亦停止该轮验证。
没有取得新增签名许可、真实控制连接、恢复范围诊断的完整编译和运行结果。
不能以原 A6 结果、生命周期 32 项或静态检查代替这些新增验收。
作为未验收候选追加 PR #41，由最新准确 head 的完整普通及 PAKE CI
确认编译、严格 Clippy、真实新回归与原恢复范围门禁；
不合并、不冻结协议、不创建 Tag/Release。
