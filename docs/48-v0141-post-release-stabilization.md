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
