# E13.2-D：实际目录恢复后的原签名收据与 Registry 完成结算

状态：PR #92 已通过全量候选与独立 main 验收；仅 root 测试范围。基线 main：e3bc8cca6a05bcd4b25e01e4b2874fa8177b85c8；
Git Tree：15dff5cb87f08f1d14f7f6ca18486f0923dc57fb。
[上一切片验收](81-e132d-second-directory-timeout.md)。

## 1. 实施范围

保留 PR #87 无收据的真实恢复对照，新增独立真实超时接收端用例。首次空闲超时、
原一次性许可、第二次 Core 凭证按值消费与准确缺失范围 GET 均复用已验收路径。
只有真实第二次 Core 成功并检查最终文件、缓存清理、两个会话的终态后才签收据。
等待发送端实际 provider 槽释放、Registry 原会话及原 Wire 仍有效后发送固定 64 字节收据。
同步文件标记只用于测试时序，不属于授权或证明。

收据沿用原 identity-proof 用途 6，签名绑定原 Context、目录摘要 SHA-256、两份原批准
和加密 Ticket envelope 摘要，不添加恢复签名用途，不变更正式生产 wire。仅 SMI4 测试
候选为固定收据增加 Kind 20，不能被正式生产 parser 识别。独立适配器帧测试验证固定长度、
原恢复请求/许可用途隔离、旧 SMI3 和错误长度拒绝，无须抑制未使用代码警告。
检查用途隔离、接收者身份、签名篡改与其他 envelope 拒绝；不把签名证明等同于实际 Core 成功。

## 2. 最终状态与资源

- 送达收据前确认原 Registry Accepted 活跃、原 once-only grant 已消费、provider 实际槽空闲。
- 接收原 Wire 的固定收据并验签，再检查 Registry、Wire 与 provider 存活，通过测试专用
  complete_delivery 映射 Completed。
- 验证原 Registry 为 Used，重复完成与再次申请 grant 均拒绝；不创建新的交付或认证会话。
- 关闭实际 provider，等待独立接收进程退出，原 Wire、Share、KSF 与 Connection 资源归零。
- 此处是 root 测试专用真实 iroh provider，不是 CandidateWorker 成功恢复或正式生产路径；
  无收据的旧正向对照保持不变。Used 是终态，不能单独区分完成与失败。

## 3. 验收与下一阶段

四工作区格式、代码规模、CI 策略、全量常规 20 + PAKE 4；八项合规真实超时恢复测试、
四项原 Worker 签名许可回归及原用途收据证明回归，检查实际原生日志。
Rebase 后独立 main 8 + PAKE 1。下一切片分别验证真实错误收据/撤销、实际 CandidateWorker
最终结算的边界，不声称本阶段已形成生产目录恢复入口。不进入 E13.2-E，不创建 Tag 或 Release。

## 4. 验收记录

- 最终候选：4cec00ca93034328e21b0aa6e7994d5765a0f897；Rebase main：c14536622c455882c109063e203a895365e9447c。
- 候选 Git Tree 与 main 一致：5cea9127e256b334fb3ffb0970fec2bd34a3e2c6。
- 候选常规 20/20、PAKE 4/4（49545016748、49545016693）；独立 main 8/8、PAKE 1/1（49555075455、49555075428）。
- 核查 Linux/macOS 实际日志，八项真实恢复、四项 Worker grant、原用途收据证明均通过。
- 下一切片：[83](83-e132d-invalid-directory-receipt.md)。
