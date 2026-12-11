# P13.1-IndependentImport：独立内容目录导入与资源基准

状态：候选。基线为已验收 main 4e945767595e5347fd8662012b8b8abaefeff946，
Git Tree 552e0c33e5ced6853b8510806df547cf61fd38ac。主线普通 CI
48719763547 20/20、PAKE CI 48719763566 4/4；R13.1-DualPath 已完成。

## 1. 不重复旧基准

现有 complete-collection-layout-v2 的十万文件场景是十万逻辑条目、
相同 payload，可去重，初始导入不计入 checkpoint 时间。既有
share_scale 基准也用固定字节模式，不区分独立内容。二者保留原语义，
不覆盖历史数据。新契约 filesystem-collection-content-v1 测量真实
文件系统目录经 sender::send 导入到 FsStore 和原 router 初始化，
不是 Store::add_bytes 合成 Collection、网络吞吐或断电测试。

## 2. 负载和正确性门禁

固定文件名和等长合成内容。repeated-v1 全部使用 0x5a 字节；unique-v1
使用八字节 little-endian 文件序号前缀，其余字节与 repeated 相同。
每次创建新临时源目录及原 sender store。源生成和 hash 计算在计时之前，
不要求源文件 fsync，不声称物理持久性。普通回归分别导入 4 个 4096
字节文件，保持原 4096 字节导入预算参数；须分别得到 1 和 4 个独立
payload。专用 runner 配对测量 1000 个 64 字节文件，无导入预算覆盖，
每个 workload 单独 native test 进程。

实际 sender 返回的文件数和总 payload 字节必须正确；独立重新加载真实
Collection，逐项核对文件名与预期 hash，读取每个不同 blob 重新计算
BLAKE3 并核对长度，要求完整 store。验证和 sync_db 后采样逻辑文件长度。
不以预期源 hash 个数代替真实导入结果。所有验证路径均尝试严格
close_checked，成功时 sender 拥有的 store 目录必须不存在。
不修改 SendHandle、导入预算或生产存储代码。资源测量函数仅从原
checkpoint 测试提取为共享 cfg(test) 模块，算法及旧指标保持不变。

## 3. 测量与证据

setup_ms 与 setup_cpu_ms 测量 sender setup（导入和 router 初始化），
排除源文件生成、独立校验、sync_db 后目录统计和关闭；verify_ms 与
close_ms 分列。setup_peak_rss_bytes 为 setup 返回时进程生命周期峰值
RSS（Windows 峰值工作集），包括此前测试准备，不是导入额外分配。
verified_store_bytes 是验证之后的 store 普通文件逻辑长度，不是
分配块数、峰值磁盘占用或真实写入流量。CPU 短时间采样为零不代表
无 CPU 开销。普通并行回归的打印指标不用于性能比较。

原 run-recovery-benchmark.py 保留 baseline/smoke 契约。增加显式
--include-import-smoke，复用 Cargo JSON 识别的唯一当前 test executable，
两种内容分别执行精确 ignored 测试；核对实际 1 passed、模式、计数、
资源指标、有限非负耗时、进程退出状态及 SHA-256 原始日志。失败保留
报告，不用预期值伪造实测。既有 Windows 原生 benchmark workflow
对相关改动运行旧三负载和新配对 smoke，同一次构建复用，无新增
普通 CI 矩阵或自动十万独立文件任务。

复跑原生 paired smoke（仓库外新证据目录）：

    python -B scripts/run-recovery-benchmark.py /tmp/sendmer-import-evidence \
      --profile smoke --include-import-smoke

显式十万独立文件测试（每文件至少八字节，最大 100000 文件、1 GiB
逻辑 payload；注意真实文件与 blob 数量可能消耗大量时间和磁盘元数据）：

    SENDMER_BENCH_IMPORT_PATTERN=unique-v1 SENDMER_BENCH_IMPORT_FILES=100000 \
      SENDMER_BENCH_IMPORT_FILE_BYTES=64 \
      cargo test --locked --all-features --lib \
      core::sender::tests::import_scale::sender_import_resource_baseline \
      -- --ignored --exact --nocapture --test-threads=1

相同配置只把 pattern 改为 repeated-v1，可形成配对数据。必须记录真实
平台、源码、工具链及负载，不能用小规模推断十万独立 blob 性能。

## 4. 当前证据和验收

Sprite Linux x86_64：独立 std-only Rust 生成器测试 2/2（其中实际
生成并验证 100000 种不同的八字节 payload），Python 证据 runner
自测 8/8、Rustfmt、代码规模与 Actionlint 检查通过。此前原
checkpoint 资源采样算法不变。当前完整 Cargo 编译在限时探测内尚未
结束，不能将生成器或解析器测试写成实际 sender 导入实测。
要求完整普通 CI 20/20、PAKE 4/4、相关原生 benchmark 实际三 checkpoint
及两 paired import 记录全部通过并核对原始证据，再执行 Rebase 与
主线独立复验。本轮保持 v0.14.1，不创建 Tag、Release 或发布 crate。
