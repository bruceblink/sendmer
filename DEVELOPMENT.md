# 开发者指南 / Developer Guide

本文件包含开发者在本仓库中常用的本地检查、Clippy 与工具链设置说明。

架构、稳定接口约定和主线迭代计划统一见：[docs/MAINLINE.md](docs/MAINLINE.md)。核心模块拆分记录也在该文件中。

## 当前模块边界

核心传输代码按以下职责组织。

- `src/core/transport` 负责 iroh endpoint、地址和 relay 入口。
- `src/core/sender` 负责发送准备、导入、provider 控制和 sender 生命周期。
- `src/core/receiver` 负责接收准备、下载重试、恢复和接收终态。
- `src/core/manifest` 负责 TM1 清单模型、路径编码和清单校验。
- `src/core/filesystem` 负责 staging、路径安全、冲突检查和原子提交。
- `src/core/receive_cache` 和 `src/core/recovery` 负责缓存生命周期和恢复快照。
- `src/core/events` 和 `src/core/progress` 负责事件 schema、顺序校验、进度和终态。

sender 和 receiver 的内部实现使用私有子模块；原有公开入口由各自的 `mod.rs` 显式重导出。
内部跨模块调用使用明确的 `use` 和最小必要的 `pub(super)`，不新增 crate 对外接口。
sender 的 lifecycle 调用 setup/validation，setup 调用 import/provider/validation；
receiver 的 entry 调用 context/download/cleanup，download 调用 retry，retry 调用
prepare/policy/limits；错误分类及关闭原语独立于入口。CLI 和弱网测试保留原集成测试目标，
但测试完整限定名包含子模块名；原有按函数名子串筛选的命令继续有效。
真实子模块的格式检查统一由 `cargo fmt --all -- --check` 执行。

单个代码文件不得超过 600 行。单个函数不得超过 120 行。核心模块使用同一事件 schema
和相同的文件提交规则，避免 CLI 和桌面客户端复制传输实现。

## 构建模式

正式发布二进制显式使用 `--all-features`，包含旧版本的全部 CLI 能力。
源码默认启用 `cli`；最小库构建使用 `--no-default-features`。独立 feature 为
`manifest`、`persistent-recovery` 和兼容的 `clipboard`（依赖 cli）。
不改变基础事件 API、传输协议和路径安全校验。禁用的能力明确返回错误。

```bash
cargo clippy --locked --all-targets --no-default-features -- -D warnings
cargo test --locked --no-default-features --lib --test features
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --workspace --bins --tests --examples
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-features --bins --tests --examples
```

## 代码大小检查

CI 和 Release Quality Gate 自动检查 Git 跟踪及新增、未忽略的 Rust、Shell、
PowerShell 和 Python 文件。文件按物理行数计数（包含空行和注释）；函数从定义签名
开始至函数体结束，包含空行和注释，不包含前置属性或装饰器。命名函数及嵌套函数
均检查，解析失败也会阻止通过。Markdown 和 workflow YAML 属于文档及配置，不计入代码文件。

本地复现（在仓库外的 Python 虚拟环境中安装固定版本的语法解析器）：

```bash
python -m pip install -r scripts/code-size-requirements.txt
python -B tests/check-code-size.py
python scripts/check-code-size.py
```

## Clippy & 项目配置
本项目在 crate 根使用了 Clippy 警告（`#![warn(clippy::all)]` 和 `#![warn(clippy::nursery)]`），并包含 `clippy.toml`（`msrv = "1.91.0"`）。为避免工具链不匹配，推荐使用 Rust 1.91 或更高版本。

## 设置工具链 (可选)
```powershell
rustup toolchain install 1.91.0
rustup override set 1.91.0
```

## 运行 Clippy (本地检查与自动修复)
```bash
cargo clippy --workspace --all-targets
cargo clippy --workspace --all-targets --fix
cargo clippy --workspace --all-targets --fix --tests
```

## 构建与测试
```bash
cargo build --workspace
cargo test --workspace
```

## 回归测试清单（发送/接收）
每次修改 `src/core/sender`、`src/core/receiver`、`src/core/filesystem` 或
`src/core/receive_cache` 后，至少确认：

- 路径安全：
- 接收端拒绝路径穿越（`..`、空段、分隔符注入）。
- 导出目标存在冲突文件时，返回错误而不是覆盖。
- 流结束语义：
- 下载流未收到 `Done` 时必须报错，不能静默成功。
- 本地已完整对象分支不能 `panic`（不得使用不安全 `unwrap` 假设）。
- 事件顺序：
- 至少保证 `Started -> Progress -> Completed/Failed` 的生命周期语义清晰。
- 资源清理：
- 失败或中断后，临时目录（`.sendmer-recv-*`）应被清理。

建议执行：

```bash
cargo test -q
cargo clippy --all-targets --all-features -- -D warnings
```

## P13.1 原生恢复资源基准

在 Rust stable 的原生环境运行，不需要额外 Python 依赖。先使用小规模演练：

```bash
python3 -B scripts/run-recovery-benchmark.py /tmp/sendmer-recovery-smoke --profile smoke
```

Windows MSVC 的完整三规模基准：

```powershell
python -B scripts/run-recovery-benchmark.py "$env:TEMP/sendmer-recovery-baseline" --profile baseline --expected-host x86_64-pc-windows-msvc
```

每次使用仓库之外的新输出目录，不覆盖以前的工件。完整基准包括 1 GiB 内存载荷和十万逻辑文件；
需要足够的可用内存与磁盘空间。独立的 GitHub Actions 工作流 **P13.1 native recovery benchmark**
可以在 Windows 原生 runner 手动执行。相关 PR 会自动触发一次同样的验收。

检查 `report.json`、`build.log` 和每个负载的原始日志。报告记录运行状态、源码/工具链身份、
日志摘要、检查点耗时、CPU、峰值 RSS/工作集、缓存和 store 逻辑字节。退出非零、超时、零测试、
负载不匹配或指标不一致均为失败。不要将十万同内容逻辑条目解释为十万独立 payload，
不要将检查点与采样耗时解释为文件传输吞吐。完整测量范围见 [主线计划 P13.1](docs/MAINLINE.md)。

## CI 日常与全量验收

普通相关源码 PR 和 main push 使用日常三平台 stable CI；适用独立邀请路径时另外运行 Linux stable PAKE。
需要完整五平台、beta/nightly、MSRV 独立邀请、重复专项与 Release 二进制 smoke 时，使用 ci/full- 前缀 PR
（相关路径命中）或在准确分支显式 dispatch。release/ 版本准备 PR 自动使用全量模式。
正式 Tag 前必须在准确 main 上手动完成两项全量工作流，并核验真实作业日志和其余发布门禁。
详细范围见 [工程验收规则](docs/plan/03-quality-and-release.md) 与 [Release 发布规范](docs/RELEASE.md)。
本地可执行 python3 -B tests/ci-policy.py 核对矩阵及触发范围，再运行 actionlint。

## R13.1 跨进程缺失范围验收

```bash
cargo test --locked --all-features --test cli recovery_ranges::persistent_receive_cache_proves_actual_missing_range_request -- --exact --nocapture
```

此用例运行真实本机 iroh-blobs 测试发送端及两个独立 sendmer CLI 接收进程，不依赖 relay。
首次进程受测试发送端限速并在持久检查点后强杀。实际恢复数据请求必须与重开的 FsStore
计算的缺失范围完全一致，并且最终输出、内容与缓存清理通过。
`recovery_range_evidence` 行记录逻辑总字节、持久已验证字节、请求缺失字节、发送端数据
载荷与非载荷字节、元数据探测的独立计数及完整 blob 数。只输出数值和固定标签，不输出
Ticket、hash、设备身份、文件路径或请求正文。
本机回环不代表真实设备网络切换；provider 字节统计也不代表链路上的 QUIC 重传字节。
全量验收的五目标 native stable CI 会重复执行并输出该记录；日常三平台 stable CI 已在全功能 CLI 回归中执行该测试，不单独重复。

## Windows 原生弱网验收

该验收使用 Windows 原生进程和本机 UDP 转发器。测试会注入限速、丢包、固定延迟、抖动和
双向断网，并检查 BLAKE3、恢复首包、完成时间、应用层重试次数、事件顺序和缓存清理。
当前 Windows runner 的实验性路径无法完全阻止 iroh 绕过用户态转发器，因此暂不作为通过条件。
具备可控 Windows 网络隔离方案后，再启用这组命令并保留完整输出。它不代表 Wi-Fi/热点切换、
两台真实设备传输或断电持久性。

在 PowerShell 中确认 Rust stable、Cargo 和 Git 可用，然后执行：

```powershell
$env:SENDMER_WEAK_NETWORK_SMOKE = "1"
$env:IROH_FORCE_STAGING_RELAYS = "1"

cargo test --locked --all-features --test weak_network_smoke local_udp_weak_network_baseline -- --ignored --nocapture
cargo test --locked --all-features --test weak_network_smoke local_udp_latency_and_combined -- --ignored --nocapture
```

需要验证真实 relay 时继续执行：

```powershell
$env:SENDMER_RELAY_SMOKE = "1"

cargo test --locked --all-features --test relay_smoke relay_only_ticket_round_trips_a_file -- --ignored --nocapture
cargo test --locked --all-features --test weak_network_smoke throttled_relay_transfer_recovers_after_sender_restart -- --ignored --nocapture
```

验收记录应包含提交版本、Windows 版本、Rust 版本、目标工具链、测试命令、随机种子、链路参数、
下行和上行转发字节、丢包计数、断网丢弃计数、恢复首包时间、完成时间、重试次数、最终 BLAKE3
和缓存目录清理结果。测试失败时保留完整 stdout、stderr、RUST_LOG 和失败阶段。

Windows 条件未满足时保留以下测试场景和用例，暂不阻塞其他开发任务。

| 场景 | 测试用例 | 注入条件 | 主要检查 |
| --- | --- | --- | --- |
| 基本回环 | W1-Control-File、W1-Control-TM1 | 无故障，1 MiB 载荷，seed `21` | 事件顺序、单一终态、最终 BLAKE3、缓存清理 |
| 限速和丢包 | W2-RateLoss-File、W2-RateLoss-TM1 | 256 KiB/s、双向 3% 丢包 | 传输完成、双向丢包计数、进度不回退、目标内容一致 |
| 断网恢复 | W3-Outage、W3-OutageWithRetry | 转发约 512 KiB 后双向断网 15 秒 | 恢复首包时间、断网丢弃计数、缺失范围复用、重试次数、缓存清理 |
| 组合故障 | W4-Combined、W4-CombinedWithRetry | 75 ms 单程延迟、50–100 ms 抖动、256 KiB/s、双向 3% 丢包和 15 秒断网 | 延迟范围、成功请求 payload 字节、最终哈希、单一终态和目录可见性 |

每个用例同时执行单文件和 TM1 目录版本。W3 和 W4 需要相同 sender identity 的重启流程。
通过条件包括 payload BLAKE3 一致、事件校验器接受完整流、断网期间没有最终目录、恢复后只请求
缺失范围、成功后缓存条目被删除。失败记录需要包含完整测试日志和注入计数。

## 关键流程说明

- `sendmer::send_handle`：
- 校验输入路径，准备 endpoint/store，导入文件后生成 ticket。
- 发送侧进度由 provider 事件流驱动，不参与主错误控制流。

- `sendmer::receive`：
- 根据 ticket 建立连接，先下载缺失 blob，再导出到目标目录。
- 导出阶段若遇冲突路径必须失败，并执行临时目录清理。
- 下载阶段若流异常提前结束（无 `Done`）必须返回错误。

## Git Hooks（提交前自动检查）
可安装本仓库提供的脚本，在 `git commit` 前自动执行：

- `cargo fmt --all -- --check`
- `cargo clippy --locked --workspace --all-targets --all-features`

安装方式：

```bash
bash scripts/install-git-hooks.sh
```

安装成功后，每次提交都会触发上述检查，任一失败将阻止提交。

## 发布前检查清单

[Release 发布规范](docs/RELEASE.md) 是唯一发行流程定义；[部署与安装手册](docs/DEPLOYMENT.md)
规定消费者安装及发布后的独立核验。[CHANGELOG.md](CHANGELOG.md) 区分已发行与未发行变更。
开发计划和阶段退出条件仍以 [docs/MAINLINE.md](docs/MAINLINE.md) 为准。

版本准备必须在独立的 `release/vX.Y.Z` 分支进行。先同步 Cargo 及所有锁文件、双语 README、
变更日志、候选发行说明和部署手册；先执行无 Tag、无上传、无发行的 rehearsal。
本地检查示例：

```bash
python -B tests/check-code-size.py
python scripts/check-code-size.py
go run github.com/rhysd/actionlint/cmd/actionlint@v1.7.12
bash tests/release-version.sh
bash tests/release-assets.sh
python3 -B tests/release-notes.py
python3 -B tests/release-rehearsal.py
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo check --locked --workspace --all-features --bins --examples
cargo test --locked --workspace --all-features --bins --tests --examples
```

只有版本准备 PR 完成审查和 Rebase，最终 main SHA 的适用 CI、五目标无上传演练、
crate dry-run 与 trusted-main 配置预检全部实际成功后，才可按 Release 规范创建正式 Tag。
`scripts/rehearse-release.ps1` 是已有 Tag 的本地核验工具，不是正式 Tag 创建前的必经步骤。
禁止为演练预先创建正式 Tag，禁止用跳过、历史成功或旧提交的结果替代当前验收。

## 提交与推送
在本地确认 lint 与测试通过后提交并推送：

```bash
git add -A
git commit -m "chore: apply clippy fixes / update README"
git push origin <branch>
```
