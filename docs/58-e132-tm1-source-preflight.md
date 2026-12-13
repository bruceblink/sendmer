# E13.2-C：TM1 无效来源有界预检

状态：已验收（2026-12-13，最终记录见第 5 节）。原候选基线 main d27d76fa6c0dc02c8357d5d7e54807b345ccbc5e，
Git Tree e27a0b726047d0ea811e0b0fe167dbf26df5ba79。
阶段计划见 [06](plan/06-secure-invitation-extension.md)，前置证据见 [57](57-e132-directory-source-rejection.md)。

## 1. 缺陷与最小修复

此前有界扫描只检查条目数、深度及可选文件数/字节限额，跳过非普通文件；
静态嵌套符号链接或特殊文件要到正式 TM1 导入时才拒绝，此时 endpoint/store 已初始化。
本候选在原扫描中调用统一来源类型判定，TM1 不跟随根链接，且不接受符号链接、
socket、设备等非目录/普通文件。目录和空目录仍合法，Legacy 扫描行为不变。
此检查在 SharePlan::new 和 prepare_endpoint 之前，独立于可选文件数或 payload 限额。
正式导入仍用 symlink_metadata 重新判定类型，保留原指纹、内容、路径和限额检查。
不改变公开类型、协议、缓存、PAKE、默认 feature、版本或 CI 矩阵。

## 2. 错误和安全边界

静态无效 TM1 来源由较晚的 filesystem/preparing/nonretryable 转为
invalid_input/preparing/nonretryable；适配器仍返回原脱敏 Core 错误，
根链接仍在适配器直接返回 InvalidSource，不产生 Core 事件。
TM1 扫描公开错误消息统一表述来源或资源限额无效，Legacy 消息不变。
不依赖错误文本作业务分类。保留导入阶段新鲜元数据复验；
本切片不承诺消除父目录替换、扫描后竞争等所有文件系统 TOCTOU 风险，
也不把源码调用顺序核对宣称为系统调用级网络/存储观测。

## 3. 回归与退出门禁

- Unix 静态嵌套文件、目录及悬空链接：真实来源，普通文件和空目录正向对照，无可选配额。
- Unix socket：真实特殊文件，验证预检拒绝、唯一失败终态、安全公开消息。
- 预检后新增链接：直接验证实际导入扫描仍拒绝。
- 真实认证目录邀请：根链接保持无 Core 事件，嵌套链接保持不批准、资源计数归零、
  合法文件与外部哨兵不变；更新稳定错误为 InvalidInput。
- 保留既有 TM1 条目、深度、精确配额、缓存、目录交付、Legacy、单文件邀请及原生测试。
  Unix 真实 fixture 不宣称 Windows 已实测符号链接或特殊文件。

须完成本地精确测试、Rustfmt/Clippy、代码规模检查、常规 CI 20/20、PAKE 4/4、
实际 Linux/macOS 测试日志、审查、Rebase 和独立 main 验收。
本切片不关闭 E13.2-C；后续继续恶意路径/清单、无半导出和嵌套组合。

## 4. 本地验证记录

Linux Sprite，Rust 1.99.1，锁定依赖、离线执行：

- Core `--no-default-features --features manifest,persistent-recovery --lib tm1_`：
  10 passed、0 failed（含新增三项与原 TM1 约束）。
- 独立适配器 `--features core-transfer --lib source_rejection`：
  2 passed、0 failed（三个真实符号链接场景）。
- 独立适配器 `--features core-transfer --all-targets`：
  102 passed、0 failed、1 ignored（既有子进程辅助入口）。
- Core 对应 feature 的 lib/tests、独立适配器 all-targets 严格 Clippy（-D warnings）通过；
  根与适配器 Rustfmt、代码规模自测及 211 个代码文件检查、release-version 合同、diff 检查通过。
- 双语 README 15 项功能状态与阶段 ID 一致；98 个本次文档相对链接有效。
  新切片仍为未发行候选，README 的 E13.2-C 总项保持未勾选。

首次 Core 构建与首次适配器全量构建因外层限时退出；随后准确源码重新完成上述验证。
本地不替代跨平台全功能 CI、实际 macOS 新测试日志或独立 main 验收。

## 5. 最终验收

PR #66 准确候选 1111574404ac42d52e9825db14858352e008726d
的[常规 CI 20/20](https://github.com/bruceblink/sendmer/actions/runs/49069944974)
及 [PAKE 4/4](https://github.com/bruceblink/sendmer/actions/runs/49069944986) 成功。
Rebase 合并为 306bdf9854dd0dee72ed12e6c7ee97153cbcdf33，
候选及 main Tree 均为 6a77f1dad6b331ba19345e822d093bcb3dd64062。
独立 main [常规 CI 20/20](https://github.com/bruceblink/sendmer/actions/runs/49070936678)
和 [PAKE 4/4](https://github.com/bruceblink/sendmer/actions/runs/49070936649) 成功。

- [Linux GNU stable](https://github.com/bruceblink/sendmer/actions/runs/49070936678/job/150944082294)、
  [macOS ARM64 stable](https://github.com/bruceblink/sendmer/actions/runs/49070936678/job/150944082373)
  实际执行三项新 TM1 测试及两项来源拒绝测试，均通过。
- 独立 [Linux](https://github.com/bruceblink/sendmer/actions/runs/49070936649/job/150944081610)、
  [macOS](https://github.com/bruceblink/sendmer/actions/runs/49070936649/job/150944081826)
  PAKE 工作区各 102 passed、0 failed、1 ignored（既有辅助入口）。
- 保留第 2 节验证边界，不宣称 Windows 实际执行 Unix fixture 或全面解决文件系统竞争。

本切片验收结束。E13.2-C 目录接收与保存功能完善仍在进行；
下一切片验证真实多层目录接收及已有目标保护，不进入 E13.2-D，不发行。
