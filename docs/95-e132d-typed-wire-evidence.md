# E13.2-D：结构化解码 GET 证据与最终结算快照

状态：PR #107 已合并并完成研发验收。基线 main 3b1970199304547301450b151a34def28b0b15ba（PR #106）。

## 范围

- 原 PR #105 使用 Debug 文本跨测试子进程保存解码请求；本切片改用 JSON 结构化快照，反序列化回 GetRequest 后按 Eq 比较完整值，不依赖 Debug 格式。
- 保留原 64 KiB 快照预算、连接代次、请求顺序、首轮四次与两轮累计八次请求、独立缓存缺失范围及 BAO 导出范围复验。
- 增加发送端实际 worker 结算并 drop 后的最终快照，核对记录与第二轮结算快照一致，拒绝新增已观察 GET。
- 增加结构化非平凡范围往返、重复请求身份、连接代次冲突及缺失字段回归。
- 此为解码值的完整性证据，不是原始 Wire 帧字节捕获、超出观察事件的网络流量证明或生产目录恢复能力。测试 JSON 不是生产协议或公开格式。

## 门禁

全量候选常规 20/20、PAKE 4/4；Rebase 后独立 main 常规 8/8、PAKE 1/1。核对实际 POSIX/Windows 正负收据恢复执行。保持生产目录网络恢复禁用，不进入 E13.2-E。

## 最终验收（2026-12-18）

- 候选 dce0dd71d91faf89e7fec493008d19c331541ecf：[常规 20/20](https://github.com/bruceblink/sendmer/actions/runs/50233654060)、[PAKE 4/4](https://github.com/bruceblink/sendmer/actions/runs/50233653984)。首次 Windows MSVC beta 两个原有 root 恢复夹具未取得凭证，日志含 iroh-blobs poisoned storage panic；[原提交失败作业复跑](https://github.com/bruceblink/sendmer/actions/runs/50233654060/job/154948192587)通过。根因未确认。
- Rebase main df7769e9f98a8959074df96ed5788aeef0660754，五个变更文件 Blob SHA 一致；[独立 main 8/8](https://github.com/bruceblink/sendmer/actions/runs/50240062924)、[PAKE 1/1](https://github.com/bruceblink/sendmer/actions/runs/50240062939)。
