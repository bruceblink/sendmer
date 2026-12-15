# E13.2-D：合规目录接收端真实超时凭证与原签名许可消费测试候选

状态：测试候选，未验收。基线 main：37ff706a869790b1420e915fe6686c4a1a841415；
Git Tree：f84d7b539e8c52c99ee69b6cef721da3035908ea。
[原签名许可与 Worker 槽验收](76-e132d-live-signed-grant.md)；
[Core 凭证](67-e132d-directory-core-recovery-evidence.md)。

## 1. 范围与顺序

root CLI 测试构建使用独立进程的真实接收端和可观测的真实 iroh provider。
复用原 SMI4 TCP PAKE、批准、加密 Ticket、协商签名绑定与 Registry Session。
发送端 Worker 与可观测 provider 共享签名请求、等待容量、Registry 原子消费、
签名许可及期限复验顺序。前者仍由 PR #86 的真实 Worker 专项覆盖；
本切片的 provider 是独立测试夹具，不宣称是生产 Worker 本身。
连接容量来自实际 iroh ClientConnected 与 ConnectionClosed 事件。

合规接收端从原批准摘要调用一次 recoverable Core；在真实数据第四个 GET
被限流暂停、空闲超时、严格结算且实际部分缓存复验形成不可克隆凭证后，
才在原控制连接签名请求。原许可验证成功且 Wire 存活后按值调用一次 resume Core。
两次调用均监控原 Wire，发生中断时取消并等待实际 Core 结算；
不重新认证或更换 Ticket，不重新设置原期限。

## 2. 观测与验收标准

独立读取已释放的 FsStore 缓存，要求实际部分字节存在且不完整；
以实际缓存 local.missing() 为比较基准，验证真实 provider 的第二次数据 GET。
要求两次各三项元数据预检、第二次数据 GET 严格等于缺失请求，
两次不同会话终态为可重试 Transferring Timeout 和 Completed；
验证嵌套文件内容、无关文件、缓存清理及原 Registry 许可不可重复使用。
测试内部结算文件仅为同步机制，不是经过签名的网络收据。
本切片不完成 Registry 的成功交付收据状态。

## 3. 待验收及未开放范围

候选须通过四工作区格式、代码规模、CI 策略、全量候选 20+4，
实际新增专项日志，Rebase 及独立 main 8+1。
此前的取消、无效签名与撤销测试仍必须通过。
本切片仅 root 测试构建使用 root 已锁定的 iroh/sha2，
独立 adapter 不增加依赖或启用 root CLI，仅声明已知配置名。
后续单独验证合规接收端许可前后撤销、许可拒绝、第二次失败不再恢复、
签名收据及最终 Registry/Worker 结算。生产目录网络恢复继续禁用；
不进入 E13.2-E，不发布。

## 4. 首轮 CI 修正（2026-12-15）

原候选 22bd25cc1d38878175c39f7fc2c4c0db7a5124ee 的 [严格 Clippy](https://github.com/bruceblink/sendmer/actions/runs/49483623286/job/152332939022) 报告三处 significant_drop_tightening。
在 provider 连接准入及两次终态检查最后一次访问后显式释放互斥锁；不抑制 lint，不改变原恢复或授权顺序。
原候选实际恢复专项在 [Linux GNU](https://github.com/bruceblink/sendmer/actions/runs/49483623286/job/152332939380)、[Linux ARM64](https://github.com/bruceblink/sendmer/actions/runs/49483623286/job/152332939329)、[macOS ARM64](https://github.com/bruceblink/sendmer/actions/runs/49483623286/job/152332939389)、[Windows GNU](https://github.com/bruceblink/sendmer/actions/runs/49483623286/job/152332938904)、[Windows MSVC](https://github.com/bruceblink/sendmer/actions/runs/49483623286/job/152332939051) 中实际通过。
这些仅为原候选测试证据，修正后必须重新跑完整候选及独立主线门禁。

## 5. 最终验收（2026-12-15）

PR [#87](https://github.com/bruceblink/sendmer/pull/87)，修正候选
fe3bbb0d06456d1b35dfe8e5092c9e7c26f63a8e，Rebase main
173f2cec43c658b73364796e4c4e97b21030b356，两者 Git Tree
c4ce11a1bc7d4c46233f078563f922fd3e0c4fb3。
[候选常规](https://github.com/bruceblink/sendmer/actions/runs/49484197629) 20/20，
[候选 PAKE](https://github.com/bruceblink/sendmer/actions/runs/49484197647) 4/4。
15 项原生矩阵实际日志均确认真实空闲超时签名恢复及四项原授权专项通过。
[独立 main](https://github.com/bruceblink/sendmer/actions/runs/49485737391) 8/8，
[独立主线 PAKE](https://github.com/bruceblink/sendmer/actions/runs/49485737418) 1/1。
三平台实际正向恢复及原授权专项均通过。Sprite 本地编译因 I/O 阻塞终止（143），
不计入通过。远程候选分支已清理，[最终审计](https://github.com/bruceblink/sendmer/pull/87#issuecomment-7726953140)。
这是独立真实 provider 测试夹具的验收，不是生产 Worker 目录签名收据完成。
下一切片见 [78](78-e132d-honest-receiver-revocation.md)。
