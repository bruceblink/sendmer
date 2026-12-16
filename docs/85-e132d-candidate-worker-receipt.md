# E13.2-D：真实 CandidateWorker 原收据成功结算与撤销取消对照

状态：已验收并 Rebase 合并。基线 main：7891b953598d22edd132467aec5d8f4ba2c14994。
上一切片：[84](84-e132d-receipt-revocation.md)。

## 范围

- 保留原 SMI4 认证、双方批准、真实 Worker 生成的 Ticket、目录摘要和单接收方限制。由独立接收进程实际调用 receive_expected_directory，核对真实两个文件、目录提交、无关文件、接收端唯一 Completed 终态及缓存清理。
- 在实际 provider 槽释放后，原控制连接传输并验证同一次交付的未篡改用途 6 签名收据。成功对照先完成原 Registry，再由真实 Worker 的 Complete 命令、close_checked 和 join 产生唯一发送端 Completed 终态。
- 撤销对照在收据验签后、交付完成前单独撤销 Registry；原控制和实际 Worker 保持存活。Registry 明确拒绝完成，实际 Worker 走 cancel_checked 和 join，发送端唯一 Cancelled；已提交的接收文件不回滚。
- 核对原会话在终态拒绝再次完成、grant、认证；实际 Worker join 时原 share 和 wire 租约仍持有，完成后双方连接、share 与 KDF 计数归零。标记文件仅用于测试协调。
- 仅新增 cfg(test) 桥接与测试。此次是真实普通目录接收后的 CandidateWorker 最终结算，不是 CandidateWorker 真实超时恢复；没有发送恢复请求或消费恢复凭证。PR #87 至 #94 的 root 专用实际缺失范围恢复用例保留，不能将两种 fixture 合称为真实 CandidateWorker 恢复。
- 不修改生产协议、正式 CLI、许可和恢复入口，仍禁止生产目录网络恢复。不进入 E13.2-E。

## 验收

全量候选普通 CI 20/20、PAKE 4/4；核查两项新增 CandidateWorker 非忽略测试、原七项 Worker 及槽、十项实际恢复、原收据绑定和目录取消原生日志。确认独立 adapter core-transfer 测试同样覆盖两项新增用例。在 Rebase 后复验独立 main 8/8、PAKE 1/1。
通过后再研究实际 CandidateWorker 超时及恢复组合和其余期限/控制竞争；不得以普通目录交付代替恢复验收。

## 实际验收证据（2026-12-16）

- PR [#95](https://github.com/bruceblink/sendmer/pull/95)，候选 712718bea232bc61440a1b14851943770242ae7c，完整 Git Tree 72cd1d06676877182dfbaa5119c457802c21fce6。初次 Clippy significant_drop_tightening 失败由显式 drop(events) 修复，未抑制 lint。修正候选 [普通 CI](https://github.com/bruceblink/sendmer/actions/runs/49723965780) 20/20、[PAKE CI](https://github.com/bruceblink/sendmer/actions/runs/49723965776) 4/4。
- Rebase main 36bb34b26a9bbf2477603cb0573902c86da4658a，完整树与候选相同。[独立普通 CI](https://github.com/bruceblink/sendmer/actions/runs/49726920637) 8/8、[独立 PAKE CI](https://github.com/bruceblink/sendmer/actions/runs/49726920536) 1/1；三平台原生日志均通过两项新增 Worker、原七项 Worker、十项真实恢复、原收据绑定和目录取消。
- Sprites 先前实际定向运行超时，不计通过；原 Windows GET 次数偏差根因未确认。下一切片 [86](86-e132d-worker-receipt-control-close.md) 验证有效收据后原控制关闭，仍不等同真实 CandidateWorker 恢复。
