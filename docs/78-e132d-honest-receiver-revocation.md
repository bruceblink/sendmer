# E13.2-D：合规目录接收端许可前与验签后撤销测试候选

状态：测试原型已通过候选及独立 main 验收，不开放生产目录网络恢复。基线 main：173f2cec43c658b73364796e4c4e97b21030b356；
Git Tree：c4ce11a1bc7d4c46233f078563f922fd3e0c4fb3。
[真实空闲超时凭证与缺失 GET 验收](77-e132d-honest-directory-recovery.md)。

## 1. 范围和状态所有权

复用 PR #87 的真实 iroh provider、独立接收端进程、实际 Core 空闲超时、
持久缓存与原签名控制。测试专用 EvidencedReceiver 在实际首次 Core 失败后按值持有原 WorkerReceiver
和不可克隆的 DirectoryRecoveryEvidence；不能从外部注入凭证。原签名许可验证成功、控制边界
通过后才构造 GrantedReceiver 状态，失败则丢弃原接收端及本地凭证。
消费方法按值取得原状态；调用 Core 之前立即检查原 Wire，Core 执行与清理时
持续监控原 Wire。无生产协议、入口或依赖变更。

## 2. 两项新增实际撤销验证

1. 许可前撤销：发送端已读到并验证真实合规 request，实际 provider 已释放槽，
   在 Registry 原子 grant 前撤销原 publication 并终止 Wire；
   接收端实际收到控制关闭错误，不能构造许可状态，原凭证被丢弃。
2. 验签后撤销：实际签名 grant 已在原控制上验签，Registry 许可已经消费。
   发送端撤销原 publication 并关闭原 Wire 后，接收端等待实际观察 EOF，
   再调用同一个按值消费入口；该入口必须在构造第二次 Core future 之前
   返回 Closed，原凭证被丢弃。

测试文件只协调进程时序，不代表授权、不代表网络收据。
第二项只证明已经被接收端实际观察的远端控制断开，不能推导出仅远端 Registry
变化尚未在网络显现时的瞬时跨网络撤销保证。
两项均保持原 data provider 存活，比较首次与撤销后独立实际 FsStore 缺失 GET，
要求只存在首次三项元数据预检和一次真实数据 GET，没有第二次请求。
保持唯一实际 Timeout 失败终态、无最终目录提交、无关文件完好、缓存保留；
原 Registry 不可重新授权，双方原控制和 Share 租约结算归零。
正向真实恢复及旧授权回归仍须通过。

## 3. 验收与后续范围

四工作区格式、代码规模、CI 策略、全量候选 20+4、三平台实际新增专项日志、
Rebase 与独立 main 8+1。后续单独验证错误或拒绝的许可、恢复中撤销、
第二次失败禁止再次恢复、签名收据与最终 Registry/Worker 结算。
本切片没有生产目录网络恢复入口，不开放 E13.2-E，不发布。

## 4. 最终验收（2026-12-15）

[PR #88](https://github.com/bruceblink/sendmer/pull/88) 候选 head
7df4508bd07983458783309e4230cf02ea1ec937；准确 Git Tree
b9400636ca93f6329ce4a7b440369510e2b142cf。
[全量候选 CI 20/20](https://github.com/bruceblink/sendmer/actions/runs/49487046724)、
[PAKE 4/4](https://github.com/bruceblink/sendmer/actions/runs/49487046649) 全部通过。
15 个原生候选矩阵日志均实际执行并通过三项真实超时恢复与撤销、四项旧 Worker 签名许可测试。
Linux/macOS 根二进制 194 passed、7 ignored，Windows 190 passed、5 ignored，均 0 failed。
ignored 为独立子进程入口。Sprite 本地指定测试达到 180 秒退出期限（124），不计为通过。
Rebase 合并提交 329f7dc51c81770ee420e4082bd37bb042ea5261，准确 Tree 一致，候选分支已删除。
[独立 main 8/8](https://github.com/bruceblink/sendmer/actions/runs/49488506940)、
[PAKE 1/1](https://github.com/bruceblink/sendmer/actions/runs/49488506934) 均通过，三平台实际专项测试通过。
撤销仅证明已观察的原控制关闭；不外推未在网络显现的远端状态。
下一切片见 [79](79-e132d-denied-invalid-directory-grant.md)。
