# E13.2-D：实际目录恢复后有效收据验签与交付完成之间撤销

状态：PR #94 全量候选已验收并 Rebase 合并；独立主线验收已完成。基线 main：7b88e2a8b0e1db01dace9c4e493c8f850712139b；候选 c51212a7befbe33ef1039d6ebe2df073c0a0175a；合并主线 7891b953598d22edd132467aec5d8f4ba2c14994。

- 普通候选 CI [49673289230](https://github.com/bruceblink/sendmer/actions/runs/49673289230) 20/20，PAKE [49673289205](https://github.com/bruceblink/sendmer/actions/runs/49673289205) 4/4。首次 macOS ARM64 Beta 作业 153002851727 取消，无执行步骤/日志；单作业重跑 153032343911 成功。
- Linux、macOS、Windows Stable 原生及重跑 Beta 日志验证十项真实目录恢复、七项原 Worker 授权及槽结算、原签名收据绑定证明。候选与主线完整 Git 树同为 de975ac3dd9e2c2c120f7e8bd867fcc6ea13e8ab。
- 独立主线普通 CI [49682433050](https://github.com/bruceblink/sendmer/actions/runs/49682433050) 8/8、PAKE [49682432920](https://github.com/bruceblink/sendmer/actions/runs/49682432920) 1/1。Linux 153035006797、macOS 153035006818、Windows 153035006860 原生日志确认十项真实恢复、七项原 Worker 授权及槽结算、原收据绑定及目录取消回归全部通过。
- Sprites 定向测试退出 124，不计为通过。此前 Windows GET 次数间歇偏差未确定根因。
上一切片：[83](83-e132d-invalid-directory-receipt.md)。

## 范围与验收

- 复用真实首次可重试空闲超时、原一次性签名许可、第二次 Core 缺失范围恢复及实际输出和缓存检查。
- 接收端在原 SMI4 控制连接发送未篡改的用途 6 签名收据。发送端验证实际收到的签名、检查原 Registry、Wire 与真实 provider，随后在调用 complete_delivery 前撤销原 Registry 所有权。
- 单独撤销 Registry，保持原 Wire 与实际 provider 存活，区分授权撤销和连接中断。原会话 check_accepted、complete_delivery 及再次 grant_resume 均须明确返回 Revoked；实际 GET 不增加，正常关闭 provider 并等待接收进程和资源结算。
- 接收端已成功保存目录并清理缓存不代表发送端成功完成交付，不回滚已提交本地文件。保留正常收据、错误签名收据及所有其他真实恢复用例。
- 仅为 root 测试 fixture 的确定性结算竞态探针，不等同于生产 CandidateWorker 结算或并发撤销完整覆盖。不新增生产接口、wire 或签名用途。
- 全量候选普通 CI 20/20、PAKE 4/4；核查十项实际恢复、四项原 Worker grant、原收据证明及三平台日志，然后 Rebase 并独立 main 8+1 复验。
- 通过后继续检查真实 CandidateWorker 最终结算，以及剩余期限和控制竞争边界；保持生产目录网络恢复禁用，不进入 E13.2-E。
