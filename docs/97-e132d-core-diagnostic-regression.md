# E13.2-D：Core 空闲超时夹具诊断捕获及脱敏回归

状态：PR #109 已合并并完成研发验收。基线 22bb4865371918417d26ccc986e668834e6b6005（PR #108）。

PR #108 引入静态拒绝阶段诊断，但首次 Windows GNU stable 的两个 Core idle recovery 测试失败时没有该诊断的订阅者。本切片为原夹具的实际 Core 恢复 future 配置局部 tracing subscriber，使用测试输出捕获，不修改进程全局订阅者或其他并行测试；新增合成错误负向测试，验证仅拒绝阶段进入日志，完整原始错误继续返回且成功不记录拒绝。

保持原有实际超时、部分缓存、篡改 Ticket/缓存、严格结算、原始 GET 和签名授权门禁。诊断不代表修复历史存储故障。既有生产目录恢复保持禁用。

全量候选常规 20/20、PAKE 4/4；Rebase 后独立 main 8/8、PAKE 1/1。无本地 Rust 运行证据时以实际 CI 为准。后续按 E13.2-D 退出条件评估生产适配器接入，不提前进入 E13.2-E。

## 最终验收（2026-12-19 核对）

- 精确候选 `bf4a4c0d22a5b30d722919b819c4a2578a57d390`，[常规 CI 20/20](https://github.com/bruceblink/sendmer/actions/runs/50245298593)、[独立 PAKE 4/4](https://github.com/bruceblink/sendmer/actions/runs/50245298500) 均成功。
- Rebase 后 main `ded6bf11fafe2e9f14c6d68c25fd0c1fa10fef5a`，本地获取两个提交并核对完整 Git Tree 均为 `1a813c85374dba51c68c30d29f78726e97edb5b1`，文件差异为空。
- [独立 main 常规 CI 8/8](https://github.com/bruceblink/sendmer/actions/runs/50247984097) 与 [PAKE 1/1](https://github.com/bruceblink/sendmer/actions/runs/50247984066) 均成功。Linux GNU、macOS ARM64、Windows MSVC stable 的实际日志均包含两项诊断回归及真实目录空闲超时凭证正向测试。Windows MSVC stable 日志也确认缓存或 Ticket 变更拒绝测试通过。
- 本地 Windows MSVC，Rust stable 1.100.1（`x86_64-pc-windows-msvc`），精确 main 代码执行 `cargo +stable test --locked --all-features --lib core::receiver::resume::enabled::directory::diagnostic_tests` 2/2、`cargo +stable test --locked --all-features --lib directory_recovery` 6/6。

E13.2-D 继续开发。历史存储异常根因仍未确认，生产目录网络恢复保持禁用。
