# E13.2-D：Windows 测试夹具失败路径进程结算

状态：PR #106 已合并并完成研发验收。基线 c70183dfe8e30e25247d6214378d749d330f4241（PR #105，已验收）。

## 问题与范围

PR #105 的 Windows GNU Nightly 曾发生辅助调试器附加超时；同一候选重跑通过，尚未确认超时根因。检查发现原夹具在 ready 等待超时或 release 文件写入失败时可能直接丢弃 Child，不能保证子进程被回收。

本切片复用测试进程所有者 Process，在启动后立即持有辅助调试器，任何异常退出路径均执行 kill/wait；附加超时显式终止并 join 辅助进程。新增 Windows 真实辅助进程的超时及回收回归。既有 15 秒附加门禁及 45 秒结算门禁不变，保留实际断点、Core Timeout、签名许可、范围和收据验收。仅测试构建，无生产协议、CLI 或恢复入口变更。

## 验收

全量候选常规 20/20、PAKE 4/4；独立 main 常规 8/8、PAKE 1/1。核对 Windows MSVC/GNU 实际执行附加超时回归及正负原生恢复测试。不得将进程回收修复等同于历史附加超时根因修复。后续再按阶段退出条件核对生产接入边界，不提前进入 E13.2-E。

## 最终验收（2026-12-18）

- 候选 9e731abcad3cae03b6e93c306a68cbc6f7805f49：[常规 20/20](https://github.com/bruceblink/sendmer/actions/runs/50219970186)、[PAKE 4/4](https://github.com/bruceblink/sendmer/actions/runs/50219970214)。
- 合并 main 3b1970199304547301450b151a34def28b0b15ba：[常规 8/8](https://github.com/bruceblink/sendmer/actions/runs/50227277366)、[PAKE 1/1](https://github.com/bruceblink/sendmer/actions/runs/50227277352)。九个变更文件 Blob SHA 与候选一致。
- 候选 Windows GNU/MSVC stable 日志、main MSVC stable 日志确认新增回收测试与两项原生恢复测试执行成功。历史附加超时根因未确认。
