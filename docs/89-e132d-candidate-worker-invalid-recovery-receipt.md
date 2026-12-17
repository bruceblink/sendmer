# E13.2-D：POSIX 真实 CandidateWorker 恢复后无效原签名收据取消结算

状态：已完成候选及独立主线验收。

基线：main `d401b3d6a05bc76ecc7cc5ec74a8078f4d37e05c`，tree `ea20ff6c7f33418d200d3864a21c7f9052942c50`。PR #98 已 Rebase 合并，候选常规 20/20、PAKE 4/4，独立 main 常规 8/8、PAKE 1/1，三平台原始日志已复核。上一切片 [88](88-e132d-posix-candidate-worker-recovery.md)。

## 范围及证据边界

- 复用已合并的 POSIX 实际 CandidateWorker 超时与单次原签名 grant 恢复夹具。首次实际超时、严格结算、独立缓存检查、第二次实际 Core 成功与双会话等原断言均保留。成功收据对照仍独立执行。
- 新增负向场景。实际恢复、输出检查完成后，接收端在原控制连接上发出篡改一个字节的原签名用途 6 收据。发送端等待实际空闲槽，读取并验证真实帧，必须得到 Identity 错误。原 Wire 与 Worker 仍有效，Registry 仍接受原会话但单次 grant 已耗尽，禁止用 EOF 或槽失效替代收据拒绝证据。
- 明确 fail_handoff 后由原 CandidateWorker cancel/join。发送端恰好一个 Cancelled 终态，不产生 Completed；再次 Registry 完成、许可或认证均不可通过。原租约在 join 后仍持有，随后全部释放。
- 接收端保持已提交的两个文件、无关文件及清理后的缓存。再次检查两个真实 Core 会话的终态。新增 receipt-sent 协调标记，保证接收端发送后的 Wire 检查发生在发送端关闭原 Wire 前，标记不负责鉴权。
- 仅测试改动，不添加生产日志、接口、依赖或协议。真实 provider 通知可获得 GET，但生产 Core 不暴露完整范围；精确 CandidateWorker 第二次 GET 与跨 Windows 恢复仍待独立证据，保留 root instrumented-provider 十项。禁止生产目录网络恢复，不进入 E13.2-E。

## 门禁

独立 main [常规 CI](https://github.com/bruceblink/sendmer/actions/runs/49910867960) 8/8、[PAKE](https://github.com/bruceblink/sendmer/actions/runs/49910868166) 1/1 和原生日志复核完成前，不提交远程候选。本地 fmt、diff、代码规模检查通过；首次两项 POSIX 实际定向预检于 300 秒期限退出 124、无输出，不能计作运行通过。重新启动定向预检并等待全量远程验收；候选常规 20/20、PAKE 4/4；核查 Linux 和 macOS 实际新旧测试以及 Windows 既有回归。Rebase 后再次独立 main 8/8、PAKE 1/1。


## 首轮候选及修复

- 候选 `65897a1b4300bb13dd8c2fcb3bcde0e22a5bd181`：[常规 CI](https://github.com/bruceblink/sendmer/actions/runs/49933390296) 20/20；Linux GNU Stable 的真实成功及无效收据各执行三次通过，macOS ARM64 Stable 各执行一次通过；Windows 既有原生回归通过。
- [独立 PAKE](https://github.com/bruceblink/sendmer/actions/runs/49933390188) 1/4；Linux Rust 1.91、Linux Stable、macOS ARM64 Stable 在 `-D warnings` 下报 `settle_invalid_receipt` 未使用，Windows 通过。原因：该辅助函数原本只有 Unix 门禁，而唯一调用者位于 root 的 `cli` + Unix 测试模块。
- 统一辅助函数门禁为 `#[cfg(all(unix, feature = "cli"))]`。不添加警告豁免，不改变 root 测试路径、生产行为、依赖及 CI 门禁。两次本地定向预检均在 300 秒退出 124，无运行通过证据。修复提交必须重新执行完整候选及原始日志核验。


## 最终验收

修复候选 `8d3e734e800838d6f16dc90ce7ab8fb8cc50d5eb`，[常规 CI](https://github.com/bruceblink/sendmer/actions/runs/49939213560) 20/20、[独立 PAKE](https://github.com/bruceblink/sendmer/actions/runs/49939213529) 4/4；三平台原始日志核验通过。Linux 两项真实 POSIX 测试各三次、macOS 各一次通过；Windows MSVC 与 GNU root 十项和 Worker 收据三项通过。见[合并前审计](https://github.com/bruceblink/sendmer/pull/99#issuecomment-7790399446)。

PR #99 Rebase 后 main `a8adcfc743ebd20aca820919ea9dc2ffd187bee5`，tree `413280358dd32bbedc1d64ce2dff9e8732ae7243` 与候选精确一致。独立 [常规 CI](https://github.com/bruceblink/sendmer/actions/runs/49941083413) 8/8、[PAKE](https://github.com/bruceblink/sendmer/actions/runs/49941083344) 1/1，三平台原始日志已复核。见[最终验收](https://github.com/bruceblink/sendmer/pull/99#issuecomment-7790522399)。后续 [90](90-e132d-candidate-worker-resume-bao-ranges.md) 仅推进实际 BAO 导出范围证据，非完整 GET 帧证明。
