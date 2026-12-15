# E13.2-D：实际目录恢复后有效收据验签与交付完成之间撤销

状态：测试候选，尚未验收。基线 main：7b88e2a8b0e1db01dace9c4e493c8f850712139b。
上一切片：[83](83-e132d-invalid-directory-receipt.md)。

## 范围与验收

- 复用真实首次可重试空闲超时、原一次性签名许可、第二次 Core 缺失范围恢复及实际输出和缓存检查。
- 接收端在原 SMI4 控制连接发送未篡改的用途 6 签名收据。发送端验证实际收到的签名、检查原 Registry、Wire 与真实 provider，随后在调用 complete_delivery 前撤销原 Registry 所有权。
- 单独撤销 Registry，保持原 Wire 与实际 provider 存活，区分授权撤销和连接中断。原会话 check_accepted、complete_delivery 及再次 grant_resume 均须明确返回 Revoked；实际 GET 不增加，正常关闭 provider 并等待接收进程和资源结算。
- 接收端已成功保存目录并清理缓存不代表发送端成功完成交付，不回滚已提交本地文件。保留正常收据、错误签名收据及所有其他真实恢复用例。
- 仅为 root 测试 fixture 的确定性结算竞态探针，不等同于生产 CandidateWorker 结算或并发撤销完整覆盖。不新增生产接口、wire 或签名用途。
- 全量候选普通 CI 20/20、PAKE 4/4；核查十项实际恢复、四项原 Worker grant、原收据证明及三平台日志，然后 Rebase 并独立 main 8+1 复验。
- 通过后继续检查真实 CandidateWorker 最终结算，以及剩余期限和控制竞争边界；保持生产目录网络恢复禁用，不进入 E13.2-E。
