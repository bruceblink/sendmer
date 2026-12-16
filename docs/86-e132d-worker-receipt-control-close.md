# E13.2-D：真实 CandidateWorker 有效原收据后原控制关闭结算

状态：PR #96 已 Rebase 合并并完成独立主线验收。基线 main：36bb34b26a9bbf2477603cb0573902c86da4658a。
上一切片：[85](85-e132d-candidate-worker-receipt.md)。

## 范围与边界

- 复用 PR #95 的独立进程实际目录接收、原 Worker Ticket、输出与缓存核查、唯一 Completed 接收终态和双方资源结算。
- 发送端在原 provider 槽释放后读取并验证原用途 6 签名收据，确认原 Registry、实际 Worker 与原 Wire 均存活，再通过测试标记通知接收进程主动关闭原真实控制连接。发送端实际观察 Closed，而非用标记替代 I/O 证据。
- 区分原控制关闭与 Registry-only 撤销：先验证 Registry 仍然 accepted 且 Worker 仍存活，随后 fail_handoff、cancel_checked 与 join，不走成功结算。原 Registry 拒绝再次完成、grant 和认证；发送端唯一 Cancelled，实际接收文件保持不变，双方连接、share 与 KDF 归零。
- 标记仅建立确定性时序，不是授权证据。保留先前成功及 Registry-only 撤销对照；此切片不修改生产协议、正式接口、权限、恢复入口或 CI。
- 此次仍是普通真实目录接收，不是 CandidateWorker 实际超时恢复。已有实际限速是全共享固定节奏，不能无歧义地模拟一次性停顿后继续。真实 CandidateWorker 超时及恢复仍需独立可控的 provider 阻塞/释放与 GET 范围观测方案，不以限速猜测或普通目录接收充当恢复证据。

## 验收

全量候选普通 CI 20/20、PAKE 4/4；三平台日志核对新增原控制关闭、原成功与 Registry-only 撤销、七项既有 Worker、十项 root 实际恢复、收据绑定和取消回归；独立 adapter core-transfer 同样覆盖三项收据测试。Rebase 后独立 main 8/8、PAKE 1/1。仅满足后才关闭切片，保持生产目录网络恢复禁用，不进入 E13.2-E。

### 实际验收记录

- 候选 `9c86686d8c35ea514cee5549109c1bf3351fd775`，Git tree `02031ae6f82e56ab4bffe1663b167f64a15b4d06`。
- [普通候选 CI](https://github.com/bruceblink/sendmer/actions/runs/49727887284)：首轮 19/20，macOS ARM64 Stable job 153186696504 中既有第二次目录超时测试意外完成传输；仅重跑该失败作业，替代 job 153208282912 通过，20/20。首轮原因未确认，重跑不是确定性修复。
- [PAKE 候选 CI](https://github.com/bruceblink/sendmer/actions/runs/49727887285)：4/4。三平台普通候选各 22 项重点回归通过，PAKE 四运行器三项真实 CandidateWorker 收据测试通过。
- Rebase 主线 `d14224202c90303189612893200a5d5c1b74bc23`，父提交与原基线一致，Git tree 与候选完全一致。
- 独立主线 [普通 CI](https://github.com/bruceblink/sendmer/actions/runs/49736471050) 8/8，[PAKE CI](https://github.com/bruceblink/sendmer/actions/runs/49736471080) 1/1，无重跑。Linux GNU 153214646605、macOS ARM64 153214646679、Windows MSVC 153214646773 每平台 22 项重点回归通过；PAKE 153214646265 三项收据测试通过。见 [合并后审计](https://github.com/bruceblink/sendmer/pull/96#issuecomment-7761806628)。
- 下一切片独立处理 root 测试夹具停顿与请求绑定，见 [87](87-e132d-directory-recovery-fixture-stall.md)。不改变生产目录恢复边界。
