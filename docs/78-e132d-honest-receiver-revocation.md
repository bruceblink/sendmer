# E13.2-D：合规目录接收端许可前与验签后撤销测试候选

状态：仅测试候选，尚未验收。基线 main：173f2cec43c658b73364796e4c4e97b21030b356；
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
