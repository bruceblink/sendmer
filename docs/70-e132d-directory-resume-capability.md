# E13.2-D：目录恢复能力与兼容性契约候选

状态：测试专用原型已完成全量候选及独立 main 验收（2026-12-14，第 5 节）。生产目录网络恢复仍禁用。
基线 main：`ec20dfb790e97cacadc844fce69c642f6bf8bab2`，
Git Tree：`22718b70d286b3f509fa426e5c8ad3e3f86f30f6`。
[原会话授权](69-e132d-directory-resume-authorization.md) ·
[签名合同](68-e132d-directory-resume-signature-design.md) ·
[Core 本地证据](67-e132d-directory-core-recovery-evidence.md)。

## 1. 兼容性选择与边界

现有 offer schema 2、P-256 suite 1、short-code mode 1 固定编码；
`Offer::parse` 拒绝不匹配的 profile 或长度。
SMI3 按阶段读取固定 Kind 和长度，不存在已验收的任意扩展跳过机制。
现有 Context 中绑定原 offer 摘要；现有指纹仅绑定 invitation ID 与发送方公钥，
不能单独证明新的能力版本或选择。
因此本候选不向旧会话插入可选帧，不复用单文件 ResumeRequest/ResumeGrant。

选择独立、明确可识别的未来 bootstrap profile，而不是在 SMI3 现有流程中猜测对端能力。
此为设计选择，不分配实际 offer schema、帧 Kind、magic 或生产能力编号。
未来实现须由可信本地邀请输入明确指定预期 profile 与原 pin，双方认证确认绑定
完整选定 offer、Context 和双方身份；不得由网络自报能力选择较宽松权限。
当前 legacy profile 继续现有普通目录/单文件行为，目录恢复始终禁用。
新 profile 不支持、缺失、未知、错误或被篡改时，不自动降级、重新认证或延长期限。
若用户需要使用旧端，只能明确发起新邀请，原会话不能变更 profile。
双方有效签名但至少一方关闭恢复时，仅允许该 profile 定义的普通传输，
不授予恢复许可；新 profile 的实际普通传输兼容性仍待实现测试。

## 2. 固定候选记录

在原双方批准、原 Ticket 交付/打开验证后、首次 Core 传输前，双方应签署
是否同意目录恢复的能力记录。当前仅对既有测试夹具的原目录签名绑定执行该编码，
不接入真实控制连接或 PAKE 状态。未来调用必须消费原类型化交付并在真实生命周期中固定协商结果。

记录固定 67 字节：2 字节无符号大端候选能力契约版本（1，**不是** bootstrap schema）、
1 字节显式本地意愿（0 或 1）、64 字节严格 Ed25519 签名。
任何其他版本、意愿值、长度均拒绝；不按对端长度分配缓冲区。
签名消息顺序：

- 50 字节 ASCII 用途域 `sendmer/invitation-directory-resume-capability/v1` + NUL。
- 1 字节角色：发送方声明为 1，接收方回复为 2。
- 473 字节原目录 request 签名消息，**仅复用其精确绑定字节，不复用签名或许可**。
  内含原 Context、完整目录摘要、双方批准记录、加密 Ticket SHA-256 和序号 1。
- 3 字节当前记录头（版本、意愿）。
- 接收方回复额外包含完整原发送方 67 字节签名记录；发送方声明没有该字段。

发送方和接收方分别直接签名 527 与 594 字节消息。
双方声明只能由原角色对应的不同密钥签发。接收方先验证原发送方记录，
发送方必须保留其原声明并严格核对回复；两项签名均有效且意愿均为 1，
仅说明此候选绑定下的双方明确同意。离线验签可能重复成功，
不能证明原 profile 的真实网络选择、远端存活、一次性消费、资源结算或 Core 失败。
候选 `ExpectedProfile` 只模拟可信本地预期，不是生产协商结果。

## 3. 后续实现门禁

1. 新 profile 的真实 bootstrap、可信定位/版本输入和双方认证绑定先独立设计，
   包含旧端双向兼容、拒绝未知版本、去除自动降级及实际控制帧截断/乱序测试。
2. 原会话中只保留一次选定的签名声明和回复；关闭/撤销/过期或状态不匹配后禁止重新协商。
   接收方不能根据本地验签结果推断发送方已收到回复。
3. 在新用途域的 request/grant 签名合同中额外绑定完整能力记录（或明确定义的摘要）
   和实际认证 profile；现有 473/537 字节测试原型及已发行单文件签名用途域不得直接改变。
4. 实际原 provider 槽释放、Worker 严格结算、控制连接存活、期限及 Registry
   原子单次消费，必须成为发送 grant 前的独立前提。无效请求不花费许可。
5. 接收方在原严格 Core 失败证据仍有效且本地策略仍许可时按值消费凭证，
   重新取得独占缓存租约并验证实际范围；不能通过能力声明创建凭证，
   也不能以能力声明或原 Ticket 代替有效 grant。
6. 真实跨进程恢复、丢失/重复/伪造帧、撤销/过期竞争、旧端与旧单文件回归、
   严格清理和实际第二次 GET 才是生产集成验收条件。

本切片不分配生产协议字段，不更改 offer、Context、现有签名、默认配置、
feature、依赖、Registry、provider 或实际 Core 恢复入口；不关闭 E13.2-D，不发行。

## 4. 验证

新增 `capability.rs` 为目录 proof 测试子模块。
六项专项覆盖双方四种意愿组合、legacy/缺失记录、未知版本（含有效签名）、
长度及意愿错误、篡改、原会话/offer/目录/批准/Ticket 替换、
原声明替换、角色/旧签名用途隔离及确定性向量。
独立 Python struct/hashlib/cryptography 生成原 4 项及新增 4 项向量，
Rust 固定向量专项交叉验证；两种签名消息 SHA-256 仅作测试证据，
实际签名直接覆盖完整消息。
无默认 feature 全目标测试 91 passed、0 failed、0 ignored。
真实网络协商、provider 槽和真实目录恢复尚未执行。

Linux Sprite 锁定依赖离线完整验证：core-transfer 全部目标 124 passed、
0 failed、1 existing ignored；无默认 feature 全部目标 91 passed、0 failed、0 ignored。
六项新增专项及原目录签名、授权、禁用回归均包含在完整测试中。
两种 feature 配置的严格 Clippy、根及两个独立工作区 Rustfmt、227 文件规模门禁、
CI 策略、发行版本、原/新 Python 向量 4/4 + 4/4、159 个变更文档相对链接、
双语 ToDo 15/15 和 diff 检查通过。
首次 core-transfer 调用发生工具传输中断，回读实际进程和完整日志确认编译及测试通过；
未使用旧二进制或静态结果代替运行。初次文档 ToDo 正则错误，仅匹配粗体条目；
修正为读取所有勾选行并核对阶段 ID 及状态，15/15 通过。
独立 Python 系统环境包含 cryptography；首个代码规模专用 venv 不含该依赖，
已切换到系统 Python 并重新验证两组固定向量。

共享邀请测试变更使用同仓库 ci/full- 候选，全量常规 20 和 PAKE 4；
候选实际日志及审查通过后 Rebase，独立日常 main 8+1 验收。
本轮不分配生产协议、不开放实际恢复、不进入 E13.2-E。


## 5. 最终验收记录（2026-12-14）

[PR #80](https://github.com/bruceblink/sendmer/pull/80) 精确候选 head
`ff0189b209682606132a5e888f259a3ce3099854`，
[全量常规 20/20](https://github.com/bruceblink/sendmer/actions/runs/49219633330)、
[全量 PAKE 4/4](https://github.com/bruceblink/sendmer/actions/runs/49219633276)。
实际五平台 stable 与四个独立 PAKE 作业日志均已核对；
六项新增能力测试、原授权、目录禁用及原单文件恢复回归通过，无未解决审查问题。
Rebase 后 main `3042a5cd8f01e999ea9b67cc161154d6edec5ab6` 的 Git Tree
`cbb55d1f1f543874994b6d91bef23638e32cdba8` 与实际测试候选完全一致。
[独立常规 8/8](https://github.com/bruceblink/sendmer/actions/runs/49220940303)、
[独立 PAKE 1/1](https://github.com/bruceblink/sendmer/actions/runs/49220940098)。
实际 Linux GNU、macOS ARM64、Windows MSVC 与独立适配器日志已核对。
合并分支已不存在。下一切片：[71](71-e132d-recovery-bootstrap-profile.md)。
