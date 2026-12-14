# E13.2-D：原目录会话一次性签名授权组合

状态：测试专用原型已完成全量候选及独立 main 验收（2026-12-14，第 5 节）。真实网络恢复仍禁用。
基线 main `b8cea5f5dbec8ba675e5a85121fde48d52028801`，
Git Tree `a3720eec371c7f9d6478092d38b38e598d8c999f`。
[Core 证据](67-e132d-directory-core-recovery-evidence.md) ·
[签名合同](68-e132d-directory-resume-signature-design.md) ·
[当前计划](MAINLINE.md)。

## 1. 范围与授权所有权

将已验收的目录签名消息组合到实际类型化 DirectorySenderDelivery 和 DirectoryOpenedTicket，
仅在 `cfg(test)` 的独立测试中调用。使用真实 PAKE 确认、双方批准、Core TM1 导入与原加密 Ticket；
接收端仍由原 open_ticket 验证 Ticket 根。原批准记录、原 Context 和加密信封摘要来自原交付对象，
不接受网络提供替换对象。不改变生产签名密钥可见性、现有单文件签名/协议或默认配置。
本轮测试夹具直接使用真实 Core 句柄读取摘要，但不运行真实网络接收或恢复。

LocalPolicy 是测试专用本地显式选择，不是新的用户配置或双方网络协商。
禁用时拒绝。候选调用顺序为：

1. 发送方检查本地选择和原授权存活，构造独立目录签名绑定。
2. 先严格验签原接收方 request，再调用既有 Registry 原会话单次许可原子操作；
   复用同一个单次许可计数，不创建独立第二份可消费状态或另一次授权。
3. 原 sender key 签署 grant，许可额外绑定原 request，再检查原授权存活。
   无效请求不消耗许可；原子消费后签名失败、发送失败、撤销或过期不恢复许可。
4. 接收方在本地显式选择后按值消费 DirectoryOpenedTicket，
   形成不可克隆 PendingDirectoryResume，绑定原 request 和原摘要。
   验签前后检查原接收方期限，按值消费 pending；
   无效 grant 或期限错误不能返回已打开对象以再次签名。
   VerifiedDirectoryResume 仅用于测试原 receipt，不提供 Core 恢复调用入口。
5. 原 Registry 不因恢复许可重新进入 Published/Authenticated，不重新交付 Ticket。
   测试用签名回执只验证原回执绑定，不能作为真实已接收/已保存数据的证据。

复用原 Registry 的 generation、owner 和 Attempt 检查及一次性原子消费，
不把目录证据类型、签名用途域与已发布单文件恢复限制混用。
所有新调用入口均只存在于测试构建；没有改动生产 Registry。
静态验签可以在远端已经撤销后仍成功：它不证明控制连接、provider 或远端状态存活。
真实网络路径必须另行校验原连接、provider 槽和严格 Core 证据；
本轮明确不把本地验签结果升级为真实第二次 Core 调用的许可。

## 2. 兼容性与下一切片

不改变现有 SMI3 帧、offer schema、Context、固定 473/537 字节签名输入、目录摘要与 receipt。
不分配生产帧编号，不允许旧单文件 ResumeRequest 表示目录请求。
后续协议设计须明确双方可识别的恢复能力、授权范围及版本/降级策略；
没有共同能力或任意端未 opt-in 时，目录恢复仍禁用，原普通目录传输与单文件行为保持。
能力选择必须由原认证会话绑定，不能由未认证的网络数据选择或放宽授权。
真实 grant 交付前需要原 provider 槽释放和 Worker/控制/期限复验；
接收端只允许符合已验收 Core 资格的证据按值消费，失败后不再次恢复。
本切片不完成这些生产接口和真实竞争测试，也不完成阶段退出。

## 3. 验证范围

测试覆盖同一真实 PAKE/目录导入及加密 Ticket、错误签名与其他合法原会话、
禁用选择、同会话旧用途域签名拒绝、两个并发申请仅一项 grant、接收端错误或过期 grant、远端撤销/过期以及原回执绑定。
完整运行证据及剩余门禁在下节记录。

## 4. 本地验收及后续门禁

Linux Sprite 锁定依赖离线执行，四项新增原会话授权专项首次通过，
加入实际同会话旧用途域拒绝与两个并发申请竞争后再次 4/4。
最终修订代码在独立适配器 core-transfer 全部目标测试中
118 passed、0 failed、1 existing ignored（含四项新专项和原八项签名专项）；
无默认 feature 全部目标测试 85 passed、0 failed、0 ignored。
两种 feature 配置严格 Clippy 均通过。
根及两独立工作区 Rustfmt、226 个代码文件规模、CI 策略、发行版本约束、固定向量 4/4、156 个相对文档链接、双语 ToDo 15 项一致性和 diff 检查通过。
两次首次编译的工具连接中断，回读实际编译及专项日志确认通过。
第一次严格 Clippy 报四项私有 proof 模块内冗余 pub(crate) 声明；
采用私有父模块内的可见性修正，不新增生产导出、不忽略 lint；
准确最终代码重新通过完整测试及严格 Clippy。
未进行实际目录网络恢复、第三方密码学审计或 provider 槽结算测试。

共享邀请测试变更选择同仓库 ci/full- 分支，全量常规 20 和 PAKE 4；
核对准确候选、实际专项日志、原单文件及目录禁用回归，审查后 Rebase，
独立日常 main 8+1 全部通过后完成本切片。
其后评估原认证会话能力协商及实际 provider 槽/Worker 结算，
不得直接启用目录网络恢复，不进入 E13.2-E，不创建 Tag 或 Release。


## 5. 最终验收记录（2026-12-14）

[PR #79](https://github.com/bruceblink/sendmer/pull/79) 精确候选 head
`76b9901f238172fa39e9772dce2959dbb1d309e5`，
[常规全量 20/20](https://github.com/bruceblink/sendmer/actions/runs/49213247848)、
[PAKE 全量 4/4](https://github.com/bruceblink/sendmer/actions/runs/49213247828)。
实际五平台 stable 日志及四个 PAKE 作业日志已核对，四项新专项及旧目录禁用、
原单文件恢复回归通过，无未解决审查问题。
Rebase 后 main `ec20dfb790e97cacadc844fce69c642f6bf8bab2` 的 Git Tree
`22718b70d286b3f509fa426e5c8ad3e3f86f30f6` 与实际测试候选完全一致。
[独立日常 main 8/8](https://github.com/bruceblink/sendmer/actions/runs/49217733494)、
[独立 PAKE 1/1](https://github.com/bruceblink/sendmer/actions/runs/49217733490)。
实际 Linux GNU、macOS ARM64、Windows MSVC 与独立适配器日志已核对。
已合并分支不存在。下一切片：[70](70-e132d-directory-resume-capability.md)。
