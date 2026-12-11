# 04 P13.1 性能与资源基准收尾

[返回主线索引](../MAINLINE.md)

## 当前状态：已验收（2026-12-11）

[PR #56](https://github.com/bruceblink/sendmer/pull/56) 已合并。首次失败候选
`2487c1408bd70b8d2c807576bf0781e04066ab35`（2026-12-11）：
[常规 CI](https://github.com/bruceblink/sendmer/actions/runs/48721450241) 2/20，
[PAKE](https://github.com/bruceblink/sendmer/actions/runs/48721450332) 4/4，
[原生资源基准](https://github.com/bruceblink/sendmer/actions/runs/48721450398) 构建失败。

[实际编译日志](https://github.com/bruceblink/sendmer/actions/runs/48721450241/job/149768581428)
指出 `src/core/sender/tests/import_scale.rs` 中 sender_import 指标格式字符串有 12 个占位符却只传入 11 个参数，缺少 import_budget_bytes 对应参数。修订候选 a29f5a15ff409ef7051f718bef455398f13c518f 补齐实际导入预算参数，保留原指标契约，并对齐编号计划。修复后的完整编译、实际导入及原生基准均通过，未合并原失败候选。

## 范围与完成条件

- [x] 修复上述确定性编译错误并审查其他实际 CI 诊断。
- [x] 重复内容与独立内容的四文件正确性回归：实际 Collection 名称/数量、内容 hash、独立 blob 数、读取重算 BLAKE3、长度、完整 Store 与严格关闭清理。
- [x] 原生证据 runner 保留旧三组 checkpoint，追加两个独立进程的 1000 个 64 字节文件 paired import smoke。核对实际 test executable、源码、环境、raw log / SHA-256、报告及退出状态。
- [x] 记录 setup/CPU、进程生命周期峰值 RSS（Windows 峰值工作集）、验证后逻辑 Store 字节、验证/关闭耗时。区分源准备、验证、导入及清理；不将逻辑磁盘长度当物理写入量或性能排名。
- [x] 常规 CI 20/20、PAKE 4/4、适用原生基准五组实际通过；审查、Rebase、代码树及独立 main 复验通过。

原十万逻辑条目使用相同内容，可去重；保留旧 checkpoint 基准和历史结果。十万独立文件、1 GiB 大负载仅显式 opt-in，不加入日常高成本矩阵，不作为所有后续功能门禁。无生产协议、默认值、依赖或版本变更。详细设计、实际资源记录和证据见 [50-p131-independent-content-import.md](../50-p131-independent-content-import.md)。

## 最终退出证据

修订候选 [常规 CI 20/20](https://github.com/bruceblink/sendmer/actions/runs/48732862132)、[PAKE 4/4](https://github.com/bruceblink/sendmer/actions/runs/48732860157)、[原生基准五组通过](https://github.com/bruceblink/sendmer/actions/runs/48732860143)。原始工件及实际日志验证见 [候选验收记录](https://github.com/bruceblink/sendmer/pull/56#issuecomment-7612945560)。

Rebase 合并 main 18a8d5f8c1514b6e0e1456d0b2fdc2902a2d55fa，Git Tree 3da166915116a3e4f0133234afe1e85a89be2be5 与候选一致；[合并后常规 CI 20/20](https://github.com/bruceblink/sendmer/actions/runs/48733953243)、[PAKE 4/4](https://github.com/bruceblink/sendmer/actions/runs/48733953096)。原生资源 workflow 为 PR/dispatch 范围，已核验的同树候选工件仍适用，不重复触发无关基准。

[最终验收记录](https://github.com/bruceblink/sendmer/pull/56#issuecomment-7615463594)。本切片结束，进入 [05 局域网发现](05-local-discovery.md)。大规模独立文件实验保留于 [10](10-external-validation-and-risks.md)，不影响当前退出。
