# E13.2-D：实际 CandidateWorker 解码请求序列复验

状态：PR #105 已合并并完成候选与独立 main 验收。基线 main ef954ccd2880c8a61ce9401b992aea13ff2f9183（PR #104）。

## 证据边界

- 仅对原有真实 CandidateWorker 测试夹具接入观察器，不改变默认发送路径。
- 首次失败结算、第二次成功结算后保存独立的 sender 观察快照。快照留在夹具临时目录。
- 预期请求独立从接收端缓存的 HashSeq 和实际 missing() 构造。
- 核对首轮四次请求和累计八次请求：两个轮次分别执行大小预检、两个元数据请求、一次数据请求；首轮数据为完整集合，第二轮为缓存缺失范围。
- 严格比较请求的 Debug 表示、顺序、连接和请求标识。连接标识与请求标识可在连接关闭后复用，因此增加由真实连接建立及关闭事件推导的连接代次。拒绝同一连接代次的重复请求标识、额外请求、原始证据变化及恢复轮复用原连接代次。原始标识仍保留用于诊断。
- 记录的是 provider 已解码的 GetRequest 表示，不是原始网络帧字节。现有 BAO 导出范围验证继续保留。
- POSIX 与 Windows 的原有有效及无效收据对照共用此断言。生产网络目录恢复继续关闭。

## 验收要求

完整候选测试 20/20、PAKE 4/4；Rebase 合并以后独立 main 测试 8/8、PAKE 1/1。CI 通过前不得标记本切片完成，不进入 E13.2-E。

## 最终验收（2026-12-18）

- 候选提交 95efc0ec08ba438d8375a004033644949344bafb；[常规 CI 20/20](https://github.com/bruceblink/sendmer/actions/runs/50194239772)，[PAKE 4/4](https://github.com/bruceblink/sendmer/actions/runs/50194239768)。首次 Windows GNU Nightly 辅助调试器附加超时；原提交[失败作业重跑](https://github.com/bruceblink/sendmer/actions/runs/50194239772/job/154879580046)两项原生恢复测试实际通过。超时根因尚未确认。
- Rebase 合并提交 c70183dfe8e30e25247d6214378d749d330f4241；八个变更文件的 Blob SHA 与候选一致。[独立 main 常规 CI 8/8](https://github.com/bruceblink/sendmer/actions/runs/50218970246)，[PAKE 1/1](https://github.com/bruceblink/sendmer/actions/runs/50218970343)。
- 当前证明为解码请求的 Debug 表示与独立缺失范围的一致性，不是原始帧字节。保留生产目录恢复禁用及阶段边界。
