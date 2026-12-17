# E13.2-D：实际 CandidateWorker 恢复 BAO 导出范围复验

状态：候选与独立 main 运行验收均通过，已 Rebase 合并。后文保留历次诊断记录。

基线：main `a8adcfc743ebd20aca820919ea9dc2ffd187bee5`，tree `413280358dd32bbedc1d64ce2dff9e8732ae7243`。PR [#99](https://github.com/bruceblink/sendmer/pull/99) 已 Rebase 合并，已同步并核对 tree。候选 [常规 CI](https://github.com/bruceblink/sendmer/actions/runs/49939213560) 20/20、[PAKE](https://github.com/bruceblink/sendmer/actions/runs/49939213529) 4/4。Linux POSIX 正负向各三次、macOS 各一次通过，Windows MSVC 与 GNU 既有 root 10 项及 Worker 收据 3 项通过；见[合并前审计](https://github.com/bruceblink/sendmer/pull/99#issuecomment-7790399446)。独立主线 [常规 CI](https://github.com/bruceblink/sendmer/actions/runs/49941083413) 8/8 与 [PAKE](https://github.com/bruceblink/sendmer/actions/runs/49941083344) 1/1；三平台原始日志已复核，见[最终验收](https://github.com/bruceblink/sendmer/pull/99#issuecomment-7790522399)。

## 本地测试设计

- 复用 POSIX 实际 Worker 原会话、首次真实超时、缓存复验、单次原签名 grant、第二次 Core 成功和正负收据用例。只在独立测试发送进程注册 tracing subscriber，消费锁定依赖 iroh-blobs 0.103.1 现有 FsStore 的 BAO 导出记录。不修改生产代码、协议、日志、依赖或门禁。
- 首次严格结算后，从独立已打开的接收缓存读取 HashSeq 与实际缺失 GetRequest，展开为有界真实 blob hash / ChunkRanges 序列。把元数据预检和缺失范围作为第二次导出的期望记录。保存当时实际发送进程的导出前缀；在第二次 Core、Worker 和进程都结束后要求前缀保持且后缀精确相等。排除额外导出、全量下载替代及只核对输出文件的弱验收。
- trace 位于测试临时目录，仅合成夹具数据，排除其它接口和生产日志。解析匹配记录时失败即拒绝，限制读取大小。运行验收必须确认真实依赖 trace 目标、字段及顺序与独立观测一致。
- 证据边界：实际 FsStore 导出范围不等于完整序列化 GET 请求；不能由此证明原始帧在无效/不存在 collection offset 上的编码，也不证明完整请求次数。现有 root instrumented-provider 十项是 GET 请求和次数的独立证据，必须保留。Windows 原生 CandidateWorker 恢复仍未证明。不进入 E13.2-E，不开放生产网络目录恢复。

## 门禁

本地 root + adapter fmt、Git diff、代码规模检查器 5/5、249 文件 600/120 通过。Sprite 两项 POSIX 定向预检在 600 秒退出 124，无运行输出；前次独立 adapter 预检也在 300 秒退出 124。仅记为环境未取得结果，不能计作运行通过。独立 main 常规 8/8 + PAKE 1/1 并核对原始日志后才允许建立远程候选；完整候选仍须常规 20/20、PAKE 4/4，核查 Linux/macOS 两项实际测试的新增范围断言及 Windows 原回归。


下一次候选需验证首轮导出前缀中的完整三项元数据预检及实际数据导出，第二轮只接受精确预期后缀。补充解析器拒绝畸形记录与范围投影的三个单元测试。根代码树已清洁，远程 main SHA 未变化。采用全量候选 CI 获取实际运行证据，不因本地环境超时跳过任何远程作业。


## 首轮远程候选及诊断

候选 `bb327b1a95a20bd656c7ef47e110831d4d0c1667`，[常规 CI](https://github.com/bruceblink/sendmer/actions/runs/50027977847) 11/20，9 个 Linux/macOS 作业均在真实首次 BAO 预检断言失败；Windows 常规作业通过。Linux GNU Stable、Linux ARM64 Stable、macOS ARM64 Stable 原始日志均显示两项实际 POSIX 用例的 `original preflight exports differ`，三个新增解析/投影单测通过。原断言未记录实际导出序列，尚不能确定是 trace 捕获、顺序或范围投影差异，禁止据此改变预期。独立 [PAKE](https://github.com/bruceblink/sendmer/actions/runs/50027977922) 3/4；Windows opt-in terminal candidate 因 `static.crates.io` DNS 解析失败而未下载 crossterm 0.29.0，尚不能计作通过。Sprite 离线复测 600 秒退出 124，无运行日志。

下一候选仅增加首次/第二次精确比对失败诊断与独立 trace filter/writer 自检标记，不写伪导出记录；只输出合成夹具的实际及预期范围，不修改生产行为、依赖或门禁。需依据新的实际日志定位差异，不能仅凭诊断修复声明验收。全量 CI 保持原门禁。


## 真实导出差异与修复

诊断候选 `a089a2f300f41d1e7ddf34743eb10510fb60c3a6` 的 [Linux ARM64 Nightly](https://github.com/bruceblink/sendmer/actions/runs/50037178327/job/154249746456) 和 [Linux GNU Nightly](https://github.com/bruceblink/sendmer/actions/runs/50037178327/job/154249746428) 两项正负场景均捕获 14 条真实 FsStore 导出记录：预检包含根全范围两次、四个子项末块范围、两个元数据全范围（8 条）；首轮数据包含根全范围两次、四个子项全范围（6 条）。原预检仅期望 7 条，缺失根 HashSeq 的内部读取。已核对锁定 iroh-blobs 0.103.1 的 `src/provider.rs::handle_get_impl`、`src/api/blobs.rs::get_bytes`、`src/store/fs.rs::export_bao_impl`：首次处理非空子项范围时先通过 get_bytes 完整读取集合根以解析 HashSeq，get_bytes 本身经 export_bao；每个 GET 最多一次此内部读取，且不构成新增 Wire GET。

修正 projection 以显式记录每个集合 GET 的根内部读取，单一 blob GET 无此内部读取。独立缓存缺失范围仍不变；保留完整序列逐条相等、数量与顺序，首轮由原来仅检查存在数据导出改为精确比较 8+6 条。补充根已发送、根未请求、仅根三种单测对照，禁止简单去重或忽略额外导出；第二次实际范围及所有平台仍待复验。没有生产逻辑变更，不以内部读取数量推断 Wire GET 数量。


## 范围复验与 Clippy 整改

修复候选 `906150674c3ad039be183b242af4282462cb1813`，[常规 CI](https://github.com/bruceblink/sendmer/actions/runs/50038008512) 19/20，[独立 PAKE](https://github.com/bruceblink/sendmer/actions/runs/50038008490) 4/4。Linux GNU Stable 的两项实际 POSIX 新范围断言各三次、macOS ARM64 Stable 各一次通过，四项范围单测通过；Windows MSVC 与 GNU Stable 各 root 十项及 Worker 收据三项通过。Linux ARM64 Stable 作业也通过。三平台 release version smoke 输出 sendmer 0.14.1。Windows PAKE DNS 故障已在新候选消失。唯一失败 [Clippy](https://github.com/bruceblink/sendmer/actions/runs/50038008512/job/154252624420)：新单测中单元素数组使用 into_iter() 触发 iter_on_single_items；改为 std::iter::once(child) 等价表达，不添加豁免、不改变断言。新提交仍须完整候选常规 20/20、PAKE 4/4、原始日志复核，Rebase 后独立主线常规 8/8、PAKE 1/1，方可验收。


## 最终验收

PR [#100](https://github.com/bruceblink/sendmer/pull/100) 最终候选 `8a504d830e9f81910638d327a2b77959f20564d6` 已通过[常规 CI](https://github.com/bruceblink/sendmer/actions/runs/50065880711) 20/20 和 [PAKE](https://github.com/bruceblink/sendmer/actions/runs/50065880685) 4/4。Linux GNU 两项 POSIX 实际恢复各三次、范围单测 12/12；macOS ARM64 两项各一次、范围单测 4/4；Windows MSVC/GNU 各十项独立 root 及三项 Worker 收据测试通过。四平台候选 release smoke 输出 sendmer 0.14.1。[候选原始日志审计](https://github.com/bruceblink/sendmer/pull/100#issuecomment-7808267361)。

Rebase 后 main `eeaae4495db2d5b199bdcc3df6aa74d123b1a2ab` 的 tree `3861439b0aa11f14007f2145ed4b92ce3c721109` 与候选一致。独立 [main 常规 CI](https://github.com/bruceblink/sendmer/actions/runs/50069655152) 8/8 和 [main PAKE](https://github.com/bruceblink/sendmer/actions/runs/50069655069) 1/1，通过三平台及 PAKE 原始日志复核。见[最终验收](https://github.com/bruceblink/sendmer/pull/100#issuecomment-7808422398)。实际 BAO 导出证据仍不等于完整 Wire GET 帧；Windows 原生实际 CandidateWorker 恢复由下一候选 [91](91-e132d-windows-candidate-worker-recovery.md) 验证。
