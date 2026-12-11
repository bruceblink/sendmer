# 04 P13.1 性能与资源基准收尾

[返回主线索引](../MAINLINE.md)

## 当前状态：待修复及验收

[PR #56](https://github.com/bruceblink/sendmer/pull/56) 未合并。核查候选
`2487c1408bd70b8d2c807576bf0781e04066ab35`（2026-12-11）：
[常规 CI](https://github.com/bruceblink/sendmer/actions/runs/48721450241) 2/20，
[PAKE](https://github.com/bruceblink/sendmer/actions/runs/48721450332) 4/4，
[原生资源基准](https://github.com/bruceblink/sendmer/actions/runs/48721450398) 构建失败。

[实际编译日志](https://github.com/bruceblink/sendmer/actions/runs/48721450241/job/149768581428)
指出 `src/core/sender/tests/import_scale.rs` 中 sender_import 指标格式字符串有 12 个占位符却只传入 11 个参数，缺少 import_budget_bytes 对应参数。修复时保持 Rust 输出与 Python 解析契约一致；先验证编译及精确小规模测试。不能合并失败候选，也不能称实际原生导入已通过。

## 范围与完成条件

- [ ] 修复上述确定性编译错误并审查其他实际 CI 诊断。
- [ ] 重复内容与独立内容的四文件正确性回归：实际 Collection 名称/数量、内容 hash、独立 blob 数、读取重算 BLAKE3、长度、完整 Store 与严格关闭清理。
- [ ] 原生证据 runner 保留旧三组 checkpoint，追加两个独立进程的 1000 个 64 字节文件 paired import smoke。核对实际 test executable、源码、环境、raw log / SHA-256、报告及退出状态。
- [ ] 记录 setup/CPU、进程生命周期峰值 RSS（Windows 峰值工作集）、验证后逻辑 Store 字节、验证/关闭耗时。区分源准备、验证、导入及清理；不将逻辑磁盘长度当物理写入量或性能排名。
- [ ] 常规 CI 20/20、PAKE 4/4、适用原生基准五组实际通过；审查、Rebase、代码树及独立 main 复验通过。

原十万逻辑条目使用相同内容，可去重；保留旧 checkpoint 基准和历史结果。十万独立文件、1 GiB 大负载仅显式 opt-in，不加入日常高成本矩阵，不作为所有后续功能门禁。无生产协议、默认值、依赖或版本变更。详细候选设计见 [PR #56 中的研究文档](https://github.com/bruceblink/sendmer/blob/2487c1408bd70b8d2c807576bf0781e04066ab35/docs/50-p131-independent-content-import.md)。本候选保留该研究文档，待完整代码门禁通过后进入 main。

退出：达到上述门禁并保存可复现资源基线后结束本轮 P13.1，进入 05；非阻塞规模研究移至 10。PR #56 修订保留编号计划结构，已在候选中补齐缺失的 import_budget_bytes 格式参数；尚须编译、实际导入及完整 CI 验证，不提前勾选验收项。
