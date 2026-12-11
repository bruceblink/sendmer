# S14.1 v0.14.1 发布后主线稳定性候选

基线：main 568155b773e88fc3c9038b533dba1bd644b16677，正式 v0.14.1 Tag 解引用到同一提交。正式发行工作流 48657518159 全部 11 项成功，发布不可变 Release job 149558863285 与 crate job 149558937671 的日志分别确认 immutable=true 和 Published sendmer v0.14.1；crates.io 实际回读 200，未 yank。独立公开 Release 查询 403，本轮不将其描述为独立资产下载或安装验证。v0.14.0 Tag 保留，原工作流 48574681821 失败，不重发或变更历史发行。

## 1. 主线失败证据

- [常规 CI 48657498385](https://github.com/bruceblink/sendmer/actions/runs/48657498385)：18/20。
- [版本契约失败 job](https://github.com/bruceblink/sendmer/actions/runs/48657498385/job/149549260556)：adapter 锁文件的 sendmer 仍为 0.14.0，而根包为 0.14.1。
- [PAKE CI 48657498374](https://github.com/bruceblink/sendmer/actions/runs/48657498374)：四个平台/工具链均在 locked normal dependency features 步骤失败。
- [Linux nightly job](https://github.com/bruceblink/sendmer/actions/runs/48657498385/job/149549260279)：第一次重复用例记录首轮真实 Timeout、已验证 1065433 字节、第二次 data GET 与第二次 Core Completed；未记录 second-stalled，结果断言及父进程屏障失败。

## 2. 最小修复

两个独立锁文件仅修改本地 sendmer package.version，解析比较确认第三方依赖、校验和及图不变。根版本继续 0.14.1。双语 README 与主线计划更新为实际发行基线，不变更历史 Release。

Quinn 0.11.12 ConnectionRef::stable_id() 使用当前连接分配地址；iroh-blobs 0.103.1 用该 ID 和流 ID 标识 provider 请求。历史 Vec::position 可能把复用的连接/流键归入已经停顿的首次 data GET。本轮为每个被拦截的 GET 更新键到最新数据序号的关联；元数据 GET 清除旧 data 关联且不消耗序号。独立真实 GET 历史记录仍完整保留，要求第二 GET 精确等于首次独立重开的 missing 范围。未改生产代码、配额、期限、协议、撤销/签名语义或测试断言；新增三个确定性回归测试，记录脱敏的 provider-key-reused。历史故障没有记录具体键复用，当前只能确认此 fixture 缺陷及其与失败现象相符，不声称穷尽所有间歇性根因。

## 3. 发行工程收敛

正式发行已切换 Ubuntu 24.04，未发布候选五目标 rehearsal 对齐该 runner。契约验证实际 target/runner 矩阵一致，测试 fixture 版本从根 Cargo.toml 读取。正式 Release Quality Gate 在创建 draft 之前增加版本、资产、发行说明、rehearsal 契约验证，防止根/独立锁文件漂移被遗漏。保留全部原安全、签名、SBOM、provenance、不可变发布、crate 门禁。无上传发行演练仍要求版本未发布；本轮版本已发行，使用 fix 分支，不尝试将已发布版本伪装为未发布候选。

## 4. 验收要求

候选以独立映射回归、格式、代码规模、版本/发行契约、actionlint、普通 CI 20/20（包括 Linux GNU stable/nightly 原重复门禁）及 PAKE 4/4 验收。合并后复核真实 main Git Tree 与独立 CI。当前只进入 S14.1，不扩大生产功能，不创建 Tag、Release 或上传 crate。

## 5. 合并后验收与 S14.1-B（2026-12-11）

PR #52 候选普通 CI [48686432732](https://github.com/bruceblink/sendmer/actions/runs/48686432732) 20/20、PAKE [48686432665](https://github.com/bruceblink/sendmer/actions/runs/48686432665) 4/4。Linux GNU stable 第五次专项实际记录 provider-key-reused，随后第二次传输到达 1 MiB throttle 屏障并通过，证明修复后的测试夹具实际覆盖了标识复用情形。Rebase 合并后的 main 为 c132dbe8a25eb811efa2366f0f0a9114c069ed41，Git Tree 与候选一致。主线 PAKE [48687642329](https://github.com/bruceblink/sendmer/actions/runs/48687642329) 和发布配置 [48687642243](https://github.com/bruceblink/sendmer/actions/runs/48687642243) 成功。

主线普通 CI [48687642309](https://github.com/bruceblink/sendmer/actions/runs/48687642309) 为 18/20。Linux ARM64 GNU nightly job [149654492796](https://github.com/bruceblink/sendmer/actions/runs/48687642309/job/149654492796) 与 Windows GNU nightly job [149654492817](https://github.com/bruceblink/sendmer/actions/runs/48687642309/job/149654492817) 都在 cancelled_manifest_export_cleans_staging_after_store_shutdown 的首次 poll 断言失败。真实 blob store 的异步导出可在第一次 poll 内完成，测试不能假定首次 poll 必为 Pending；日志没有证明生产取消路径失效。

S14.1-B 候选仅在 cfg(test) 下引入 task-local 导出进度屏障。两个现有真实 FsStore 测试分别对 Legacy 与 TM1 导出，在收到第一个非错误导出进度、尚未消费进度且未提交最终路径时暂停并取消外层 future。若未到达屏障就完成、返回错误或超时，测试失败。保留缓存内容、staging 所有权、关闭后清理以及最终路径未提交断言；增加屏障即时就绪、无泄漏与提前失败回归。在两个实际失败的 nightly 平台各重复运行两个测试五次。不改变生产导出、存储关闭、取消及原子提交语义，不声称每次取消时底层 copy 必然仍在执行，也不使用重试掩盖失败。

Sprite 原环境连续返回 HTTP 502；当前候选基于准确 main 的 GitHub 源码构造，完整格式、Clippy、构建和测试尚待 CI。只有普通 CI 20/20（含两个平台专项重复门禁）、PAKE 4/4 和合并后主线全部通过才关闭 S14.1。R13.1/P13.1 暂不提前开始；版本和历史发行不变。
