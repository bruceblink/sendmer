# E13.2-D：真实超时目录接收端许可拒绝与错误签名许可

状态：测试原型已通过候选及独立 main 验收，不开放生产目录网络恢复。基线 main：329f7dc51c81770ee420e4082bd37bb042ea5261；
Git Tree：b9400636ca93f6329ce4a7b440369510e2b142cf。
[许可撤销验收](78-e132d-honest-receiver-revocation.md)。

## 1. 原有授权边界

复用真实 iroh provider、独立接收端进程、实际 Core 空闲超时结算、持久部分缓存和原签名控制。
真实首次失败后，EvidencedReceiver 持有原 WorkerReceiver 与不可克隆的 DirectoryRecoveryEvidence。
只有原请求对应的原签名许可验签成功且原 Wire 边界有效，才建立可消费的 GrantedReceiver。
本切片不更改该状态所有权、生产协议、Core 接口、功能开关或依赖。

## 2. 两项负向测试

- 发送端拒绝：实际读到并验证原请求、实际 provider 已释放槽，局部策略返回 ResumeDisabled，
  在 Registry grant 和签名发送前停止；终结原 accepted handoff，禁止重新授权。
  关闭原控制后，接收端必须实际得到 Closed。现有 SMI4 没有专用拒绝帧，
  此项仅验证本地拒绝和原控制关闭，不新增或宣称独立网络拒绝原因。
- 错误许可：发送端通过同一原 Registry 原子 grant 和真实签名序列，
  仅在测试写出之前翻转原签名的一位，发出实际 Kind 19 的 64 字节许可。
  保持发送端原控制连接，等待接收端实际验签返回 Identity（非 EOF）。
  在终结原 accepted handoff 前直接验证再次 grant 已返回 Used；
  不回滚已消费的 Registry grant，原 handoff 终结后仍不可重新授权。

两项均要求唯一真实首次 Timeout 终态、无任何新 Core session、无最终目录提交、无关文件完好；
provider 保持在线，独立比较首次与拒绝后的真实 FsStore 已验证缺失范围及 GET 记录，
只有首次三次元数据预检和一次数据 GET，没有第二次 GET。
原控制连接及 Share 租约结算归零。保留正向恢复和两项撤销测试、原 Worker 四项签名回归。
文件标记仅协调测试进程。不得将本地恢复凭证解释为远端许可。

## 3. 验收和后续

四工作区格式、代码规模、CI 策略、全量候选 20+4、实际专项日志、
Rebase 合并以及独立 main 8+1。后续单独验证恢复执行中撤销、第二次失败禁止第三次恢复、
签名收据与最终 Registry/Worker 结算。未完成全部阶段验收时，不开放生产目录网络恢复，
不进入 E13.2-E，不创建 Tag 或 Release。

## 4. 最终验收（2026-12-15）

[PR #89](https://github.com/bruceblink/sendmer/pull/89) 候选 head
770ba4c0863d87d8b14ee2da4737729f99d90f3f；准确 Git Tree
cb1a6570c3d1b46e88ec0f3feac5b41691121525。
[全量候选 CI 20/20](https://github.com/bruceblink/sendmer/actions/runs/49489577441)、
[PAKE 4/4](https://github.com/bruceblink/sendmer/actions/runs/49489577584) 均通过。
15 个原生矩阵实际日志均通过五项真实超时恢复、撤销、拒绝及错误许可测试和四项原 Worker 签名许可测试。
Linux/macOS 根二进制 196 passed、7 ignored，Windows 192 passed、5 ignored，均 0 failed。
ignored 为独立子进程入口。Sprite 本地指定测试达到 180 秒退出期限（124），无运行日志，不计为通过。
Rebase 合并提交 b20e4251f66698081442b2f0c61afe9693dd6da6，准确 Git Tree 一致，候选分支已删除。
[独立 main 8/8](https://github.com/bruceblink/sendmer/actions/runs/49491177941)、
[PAKE 1/1](https://github.com/bruceblink/sendmer/actions/runs/49491177916) 均通过，三平台实际专项日志通过。
下一切片见 [80](80-e132d-running-directory-revocation.md)。
