# E13.2-D：目录恢复实际第二次传输执行期间的原控制撤销

状态：PR #90 仅测试切片已完成候选及独立主线验收。基线 main：b20e4251f66698081442b2f0c61afe9693dd6da6；
Git Tree：cb1a6570c3d1b46e88ec0f3feac5b41691121525。
[许可拒绝与错误签名验收](79-e132d-denied-invalid-directory-grant.md)。

## 1. 边界

复用原独立接收端、真实 iroh provider、实际 Core 空闲超时证据、原会话一次性签名许可。
保持按值消费 GrantedReceiver 的唯一 Core 恢复入口及实际 Wire monitor，不改变生产接口或协议。
首次实际超时仍须结算并证明有效部分缓存。只对本测试调整空闲超时为 5000 ms，
对第二次实际 data GET 测试限速，以确保真实 Core 有机会发出节流后的新增进度事件。

## 2. 运行中撤销时序及独立证据

- 首次真实超时后重开 FsStore，记录独立验证的局部字节量和准确缺失范围 GET。
- 实际原 Registry grant 消费及验签后，使用同一个按值消费入口开始第二次 Core 传输。
  三次真实元数据预检及第四次实际 GET 必须匹配首次缺失范围。
- 原 provider 按实际 connection/request ID 观察第八次 GET，允许新增数据并限速，
  在其实际 throttle 拦截处阻塞剩余数据。接收端实际第二会话进度必须超过初次独立缓存量
  至少 128 KiB，且小于总量。文件标记仅协调测试时序，不签发许可或触发取消。
- 确认 provider 实际忙、原控制仍有效、Registry grant 已消费后，撤销原 publication，
  观察原 Registry 拒绝再授权并关闭原 Wire。保持 provider 存活，
  只有原 Wire monitor 观察实际关闭并取消 Core，等待第二次 Core 结算。
- 接收端必须返回 Closed，第一会话唯一终态为真实 Timeout，第二会话唯一终态为 Cancelled，
  不产生第三个 Core 会话、不提交最终目录，保留无关文件及缓存。
- 发送端等待真实 provider connection 释放，重开 FsStore：仍不完整，实际已验证字节量至少增长 128 KiB，
  缺失请求变化。实际 GET 记录保持八项（两组各三次预检和一次数据请求），没有第三次数据 GET。
  不将字节增长外推为所有缓存范围的完整逐区间保持证明。原控制及 Share 租约最终归零。

仅证明实际观察原控制关闭后的取消，不保证远端状态在未传递到接收端前瞬时生效。
不以模拟终态代替真实网络传输，不改变生产目录恢复禁用状态。

## 3. 验收与后续

四工作区格式、代码规模、CI 策略及全量候选 20+4；六项合规实际超时恢复、撤销、拒绝与错误许可，
四项原 Worker 签名许可回归，实际原生日志。Rebase 合并后独立 main 8+1。
后续单独验证第二次可重试失败禁止第三次网络恢复，签名收据及最终 Registry/Worker 结算。
不提前进入 E13.2-E，不创建 Tag 或 Release。

## 4. 实际验收记录

- 候选 head：924dbee88c64183417e1b39cb1df5371d9c3ad42；
  Git Tree：da56d73e5fcdd6340a72adf38b9f9f786d9613d0。
- 候选 [常规 20/20](https://github.com/bruceblink/sendmer/actions/runs/49492835209)、
  [PAKE 4/4](https://github.com/bruceblink/sendmer/actions/runs/49492835299)。
- Rebase 后 main：035edcab7c84fea7a2e0c6b3ea0fe7e30428068e，准确 Git Tree 与候选相同；
  已合并远端分支不存在。独立 [常规 8/8](https://github.com/bruceblink/sendmer/actions/runs/49495236969)
  与 [PAKE 1/1](https://github.com/bruceblink/sendmer/actions/runs/49495236977) 均通过。
- 独立主线三平台 actual native logs 的新增执行中撤销测试均为 ok；
  Linux/macOS root 测试 197 passed、7 child-only ignored；Windows 193 passed、5 child-only ignored；
  零失败。PAKE 独立作业 116 no-default、158 opt-in passed，零失败。
- 本地 Sprite 180 秒编译超时未计作本地执行成功。参见 [PR #90](https://github.com/bruceblink/sendmer/pull/90)。
- 下一切片：[实际第二次空闲超时耗尽原许可](81-e132d-second-directory-timeout.md)。
