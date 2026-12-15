# E13.2-D：实际目录恢复后错误原签名收据拒绝

状态：测试候选，尚未验收。基线 main：c14536622c455882c109063e203a895365e9447c。
上一切片：[82](82-e132d-directory-receipt.md)。

## 范围与验收

- 复用真实首次可重试空闲超时、原一次性签名许可和第二次 Core 缺失范围恢复。
- 接收端先检查最终文件、无关文件、缓存清理及 Core 终态，再在原 SMI4 控制连接发送一字节篡改的用途 6 收据。
- 发送端在真实 provider 空闲且原 Registry、Wire 及 provider 保持有效时拒绝错误签名，显式 fail_handoff，不执行 complete_delivery。
- 确认原 Registry 终态拒绝再次完成及再次 grant；实际 GET 请求数量不增加；关闭 provider 并等待接收进程退出，资源归零。
- 接收端真实 Core 成功不代表发送端已完成交付。保留有效收据、无收据及其他真实恢复用例。
- 不扩展生产 wire、正式恢复入口或签名用途；此 root 测试 fixture 不等同于 CandidateWorker 实际完成。
- 全量候选普通 CI 20/20、PAKE 4/4，核查九项实际恢复、四项原 Worker grant 及原收据证明；Rebase 后复验独立 main 8+1。下一切片为收据阶段撤销与 CandidateWorker 最终结算。
