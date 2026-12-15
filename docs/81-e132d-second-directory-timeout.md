# E13.2-D：实际第二次空闲超时耗尽原一次性目录恢复许可

状态：仅测试候选路径，PR #91 已验收并 Rebase 合并。
全量候选 20/20、PAKE 4/4，独立 main [8/8](https://github.com/bruceblink/sendmer/actions/runs/49533750943)、
[PAKE 1/1](https://github.com/bruceblink/sendmer/actions/runs/49533750874)。
主线 e3bc8cca6a05bcd4b25e01e4b2874fa8177b85c8，Git Tree 15dff5cb87f08f1d14f7f6ca18486f0923dc57fb。
基线 main：035edcab7c84fea7a2e0c6b3ea0fe7e30428068e；
Git Tree：da56d73e5fcdd6340a72adf38b9f9f786d9613d0。
[执行中撤销验收](80-e132d-running-directory-revocation.md)。

## 1. 实施边界

复用已验收的原 SMI4 认证控制、真实 iroh provider、一次性签名许可及按值消费的
Core 目录恢复凭证。首次真实空闲超时结束后，独立重开 FsStore 记录实际局部缓存量
及准确缺失范围。采用与执行中撤销相同的第二次 GET 测试限速及真实 throttle 阻塞；
仅本项和执行中撤销测试使用 5000 ms 空闲超时。

第二次传输至少增加 128 KiB 真实进度，随后 provider 暂停该数据请求。发送端保持原
控制及 provider 存活，不撤销 publication，不发送取消。接收端通过同一凭证消费入口
得到 Core 失败而非 Closed，实际事件为两个不同会话各一次 Failed(Timeout,
Transferring, retryable)，不产生第三个会话。retryable 是 Core 错误分类，不是新的网络许可。

## 2. 结算及独立证据

- provider 第八次实际 GET 必须精确匹配首次独立观察的缺失范围，第二次数据连接
  确认活动；原 Registry 显示 grant 已消费。
- 接收端退出之前不关闭发送端原 Wire；接收端在 Core 失败返回前检查实际控制边界。
  不以模拟终态或控制撤销替代真实空闲超时。
- 实际第二会话终态之后，保持原 Registry grant 消耗状态，终结原 handoff，
  再次申请许可仍返回 Used；原控制及 Share 结算归零。
- 等待实际 provider 槽释放后重开 FsStore，要求实际验证缓存至少增长 128 KiB，
  仍然不完整，缺失范围发生变化，实际 GET 记录保持八项，无第三次请求。
  不提交最终目录，没有临时输出，保留无关文件。字节增长不代表逐区间单调性。
- 只验证合规接收端在这一路径不会自动重启，Registry 独立拒绝再授权；不把
  本地 Registry 检查称为额外真实 Wire 重放测试。

## 3. 验收与后续

四工作区格式、代码规模、CI 策略和全量常规 20 + PAKE 4；七项合规实际超时恢复、
撤销、拒绝及耗尽许可，四项原 Worker 签名许可回归，核对实际原生日志。
Rebase 后独立 main 8 + PAKE 1。下一切片单独验证签名收据和最终 Registry/Worker 结算。
生产目录网络恢复保持禁用，不变更生产协议或接口，不进入 E13.2-E，不创建 Tag 或 Release。
