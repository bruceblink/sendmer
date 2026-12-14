# E13.2-D：独立认证 profile 与控制帧测试原型

状态：测试专用原型已完成全量候选及独立 main 验收（2026-12-14，第 6 节）。生产目录网络恢复保持禁用。
基线 main：`3042a5cd8f01e999ea9b67cc161154d6edec5ab6`，
Git Tree：`cbb55d1f1f543874994b6d91bef23638e32cdba8`。
[目录恢复能力契约](70-e132d-directory-resume-capability.md) ·
[原会话授权](69-e132d-directory-resume-authorization.md) ·
[Core 恢复证据](67-e132d-directory-core-recovery-evidence.md)。

## 1. 目标与选择

在现有 SPAKE2/P-256、身份签名、确认 MAC 与 AEAD 原语上验证独立 bootstrap profile；
不从网络自报能力自动切换，不向旧 SMI3 插入可选帧。
候选仅存在于 `cfg(test)` 的 bootstrap 子模块和旧控制协议回归测试。
不分配正式协议编号、不启用任何生产监听器、CLI、配置、feature 或目录恢复。

测试原型选择 offer schema 3 与独立 magic SMI4。它们是本切片内的实验值，
不是已冻结、注册或发布的 wire contract。suite、short-code mode、其他字段长度不变。
接收方必须通过可信本地输入明确选择 RecoveryV1 与原完整 pin；
Legacy、未知 schema、错误长度、错误 pin、已过期 offer 一律拒绝。
旧协议仍使用原 schema 2 与 SMI3，无隐式回退路径。

## 2. 精确绑定与帧边界

候选 offer 复用原固定字段编码，仅替换 5 字节 profile 中的 schema。
解析时先检查实际域、长度及候选 profile；在固定长度临时副本中复用旧字段校验，
恢复原类型以验证 UUID、公钥、端口与期限。不对归一化副本计算会话摘要。
原发送方和接收方 Context 的 envelope_digest 均为完整实际候选 offer 的 SHA-256；
其余 Context 字段及原身份、密码学用途编码不变。
相同 invitation ID 和公钥的旧 offer 与候选 offer 有相同 v1 pin，但不同 offer digest。
原发布方必须核对 hello 中的实际摘要，不将 pin 单独当作版本证明。
更改候选 offer 的端口或把 hello 摘要替换为旧摘要，不能进入原认证会话。

候选控制帧头为 4 字节 SMI4、1 字节 Kind、4 字节大端长度。
沿用实验内固定 Kind：Offer 13、Hello 14、ReceiverShare 1、SenderShare 2、
ReceiverMac 3、SenderMac 4、Ready 5。
长度由当前本地期望 Kind 决定，分别为 OFFER_BYTES、80、129、129、32、32、64 字节。
先读取并比较精确 9 字节头，再读固定栈数组；不会按对端长度动态分配或选择解析器。
错误 magic、Kind、顺序、长度、截断头或体均拒绝，不尝试解释成旧帧。

## 3. 本轮实际验证

- 候选解析器拒绝旧 offer、错误本地 profile、未知 schema/suite/mode、
  低阶公钥、无效长度、错误 pin 与到期期限；原旧解析器拒绝候选 offer。
- 原发布方拒绝旧 hello、改写摘要、端口替换、错误长度及过期。
- 实际 SPAKE2 同码但不同 offer Context 的两端确认 MAC 均失败；
  原接收方、发送方的旧 Context share 签名不能跨 profile 使用。
- 真实 loopback TCP 测试依次传输候选 offer、hello、双向签名 share、
  双向确认 MAC 和 ready 证明；随后验证真实 AEAD 合成载荷加解密。
- 候选固定帧解析器拒绝精确旧 magic、未知 Kind、乱序、过大长度与所有截断前缀，
  不读取错误头后的 body。
- 原生产 SMI3 发送方、接收方经真实 loopback TCP 收到等长、等 Kind、
  仅 magic 不同的 SMI4 头后均返回 Frame，连接及 KSF 计数归零。
  不发送候选 body，确保未越过原协议解析边界。

前五项仅测试候选，最后一项调用实际旧 ControlOwner。
候选 TCP 测试使用本地连接、每次 I/O 超时与合成载荷；
不是生产绝对会话期限、Registry 准入、真实双向目录批准、原 Ticket、
控制连接存活、provider 或 Worker 结算的验收。
既有测试用 `NOW` 模拟 offer 时间，不证明真实墙钟或单调时钟生命周期。

## 4. 后续实施门禁

1. 将经实际原会话确认的 profile 与双方签名能力记录固定到类型化目录批准、
   原加密 Ticket 和一次性许可。设计并冻结完整能力记录摘要及新的 request/grant
   用途编码；旧单文件和既有目录原型固定向量不变。
2. 保证真实会话状态只接受一组能力声明/回复，不重复协商；
   新 profile 的真实控制所有权、绝对期限、撤销、资源预算和错误脱敏需单独验证。
3. 验证实际原 provider 槽释放和 Worker 结算后才允许原 Registry 单次 grant。
   接收端仍需真实 Core 失败证据、重新独占租约及实际缺失范围复验。
4. 真实控制连接中的丢失/重复/错误帧、过期/撤销竞争、旧端与旧单文件回归、
   严格清理及第二次实际 GET 全部验收后，才审查是否允许生产目录恢复。

本切片不进入 E13.2-E，不创建 Tag 或 Release。

## 5. 本地验收及候选门禁

Linux Sprite 锁定依赖离线执行：
六项新增专项均通过，独立适配器 core-transfer 全目标 130 passed、0 failed、
1 existing ignored，无默认 feature 全目标 97 passed、0 failed、0 ignored。
两种 feature 配置严格 Clippy 通过。初次编译缺少测试模块的 Sender 导入，
补齐后五项首批测试通过；首轮 Clippy 报冗余 clone，移除后重新执行最终两组完整测试和 Clippy。
core-transfer 工具连接中断后回读实际进程与完整日志确认通过。
在独立工作树准备候选，PR #80 合并后重新取得远端 main，
精确 Git Tree 相同，切换至合并提交后执行最终完整验证。

根及两个独立 workspace Rustfmt、229 文件规模检查、CI 策略、发行版本、
原目录签名与能力固定向量 4/4 + 4/4、164 个变更文档相对链接、
双语 ToDo 15/15、diff 检查通过。
共享邀请测试变更使用同仓库 ci/full- 候选，全量常规 20 和 PAKE 4；
准确候选实际日志及审查通过后 Rebase，独立日常 main 8+1 验收。


## 6. 最终验收记录（2026-12-14）

[PR #81](https://github.com/bruceblink/sendmer/pull/81) 精确候选 head
`d1f662b479d0a026683e32ec9c00f9cb70380b93`，
[全量常规 20/20](https://github.com/bruceblink/sendmer/actions/runs/49222250879)、
[全量 PAKE 4/4](https://github.com/bruceblink/sendmer/actions/runs/49222250910)。
实际五平台 stable 与四个独立 PAKE 作业日志均已核对；
六项新增 profile 测试、目录禁用及原单文件签名恢复回归通过。
Rebase 后 main `51e32fd642a9f0ab803194c772d878dd8fb77a0c` 的 Git Tree
`fe020641b0b7e9f951fb175b0946f3c6abc02f84` 与测试候选完全一致。
[独立常规 8/8](https://github.com/bruceblink/sendmer/actions/runs/49277786814)、
[独立 PAKE 1/1](https://github.com/bruceblink/sendmer/actions/runs/49277786887)。
实际三个 native 作业与独立适配器日志已核对，合并分支已不存在。
下一切片：[72](72-e132d-authenticated-capability-binding.md)。
