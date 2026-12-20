# 03 工程验收、合并与发布

[返回主线索引](../MAINLINE.md)

## 切片执行

1. 每个切片开始前同步并核对实际远端 `origin/main` 与本地 `main`，再以主线索引、专题记录和当前工作区为事实来源。一次只推进一个主线切片；先定义范围、适用验收条件、退出条件和回退边界。需要远端验收时，核对该切片明确指定的提交和作业。
2. 优先低成本本地格式、语法、编译及精确测试，尽早发现确定性编译错误。适用时执行以下命令；本地缺依赖或权限必须如实记录，不能用旧二进制或静态检查冒充完整运行结果。
3. 日常代码开发直接在 `main` 完成审查和本地适用验收。每个切片单独暂存、创建一个有范围的提交并推送到 `origin/main`。日常推送后不轮询 GitHub Actions。
4. 当切片退出条件明确要求安全、跨平台或阶段 CI 证据时，按要求触发指定工作流，并核对测试所用的准确 `main` 提交、作业结果和日志。保留适用的全量及专项验收，不以一次复跑宣称历史缺陷已修复。
5. 纯文档改动不增加代码矩阵运行；沿用当前路径过滤，检查链接、完整性和 diff。发行准备继续使用独立候选 PR、候选审查和 Rebase 流程，具体要求见“版本与发行”。

```sh
cargo fmt --all -- --check
cargo check --locked --workspace --all-features --bins --tests --examples
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-features --bins --tests --examples
```

涉及公开 API 增加 rustdoc、示例、兼容与迁移；涉及 CLI/安装器/workflow 增加参数、原生 smoke、actionlint 和相应发行契约。代码规模保持文件 600 行 / 函数 120 行的现行门禁及自测，MSRV 1.91、默认与最小 feature 合同不变。

## CI 分层与触发范围

### 日常开发

- 常规 CI 现有触发器覆盖相关代码 PR 和 `main` push。日常功能开发直接在 `main` 推送，CI 包含 8 个常规作业。Linux GNU、macOS ARM64、Windows MSVC 各执行 stable 全功能测试；保留 workflow/代码规模/发行契约、安装器测试、格式及严格 Clippy、MSRV API、最小及默认 feature 合同等五个固定作业。
- 保留上述三个平台实际原生交互/控制台测试，以及 Linux GNU 的隔离 QUIC、IPv4 multicast 证据。缺失范围测试仍在全功能测试中执行，不另行重复打印专项日志。
- 适用 PAKE 1 个 Linux stable 独立工作区作业，保留独立 feature 图、密码向量、真实协商、批准、终态、脱敏、Core 组合和独立终端。仅 Core 单元测试、历史设计文档、独立 discovery 或其他无关路径不触发 PAKE；生产 Core 依赖、共享邀请源码、独立适配器、相关 fixture 和锁文件仍触发。
- 纯文档及无关编辑器配置不触发日常代码矩阵。工作流、构建配置、实际源码、测试及发行脚本等采用明确路径清单。发布演练自动触发范围限于版本、锁文件、发布配置、安装器及发行说明等相关路径；只读配置预检仅自动检查发行配置变更，发布前仍须显式验收。

### 全量验收

- 同仓库 release/ 与显式 ci/full- 分支的 PR，在各工作流相关路径命中时使用全量模式；显式 workflow_dispatch 也始终使用全量模式。直接在 `main` 完成且退出条件要求远端证据的切片，按准确 `main` 提交手动触发所需工作流。发布候选仍按候选 PR 和最终 `main` SHA 分别验收。
- 全量常规 CI 有 17 个作业（四平台 stable/beta/nightly 与五个固定作业）；全量 PAKE 有 4 个作业（Linux stable/MSRV、macOS stable、Windows stable）。因此全量发行验收为 17+4 个作业。
- 保留 Linux GNU stable/nightly 签名恢复各五次专项、各两次全量并行 CLI；Linux ARM64 GNU nightly 与 Windows MSVC nightly 导出取消各十次；Windows MSVC beta 撤销 Ticket 五次；stable 四目标缺失范围专项日志和 Release 二进制 smoke 均保留于全量模式。
- 涉及 CI 策略本身、平台专属行为、认证/恢复安全边界或阶段退出时，维护者显式选择适用全量/专项验收，不以日常矩阵推导未执行平台或工具链的结果。此类远端验收应指定准确的 `main` 提交，并核对对应作业终态。发布准备 PR 及准确最终 main SHA 必须取得全量常规和全量 PAKE 证据。
- A13.1-B 的独立 discovery 格式、Clippy、MSRV 单测及 Linux GNU stable 实际隔离 multicast 门禁保留。原生资源基准仍只在相关路径或显式 dispatch 执行；真实 relay、物理网络及大规模实验保持显式 opt-in。

日常两项工作流均适用时为 8+1 个作业；仅常规 CI 适用时为 8。全量两项工作流均适用时为 17+4 个作业。此为矩阵数量而非 runner 时长或计费承诺。具体定义及回归契约以实际工作流和 tests/ci-policy.py 为准。

## 版本与发行

v0.14.x 是维护与验证基线；v0.15.0（发现适配）、v0.16.0（目录邀请）、v0.17.0（文本与批量）是建议范围，不冻结版本号或发布日期。实际版本依据公开接口、协议兼容性和产品改动确定；测试/文档变更不单独要求发行。

[Release 发布规范](../RELEASE.md) 是具体发行流程的唯一规范；[部署与安装手册](../DEPLOYMENT.md) 定义交付验收，[变更日志](../../CHANGELOG.md) 是面向用户的版本记录。发行前同步根及独立锁文件、双语 README、CHANGELOG、候选发行说明、部署说明及正式/演练目标矩阵。版本准备 PR 通过候选审查与适用 CI 后 Rebase；最终 main SHA 的显式全量普通 CI、全量 PAKE、四目标无上传演练、crate dry-run 与 trusted-main 配置预检全部成功后，才可创建正式 Tag。任何缺失、跳过、失败、取消或 SHA 不一致均阻塞。纯文档路径过滤不适用于版本准备，因为 Cargo.toml 和锁文件实际变更必须触发对应门禁。正式流程保留 immutable Release、归档校验、Sigstore、SBOM、provenance、实际安装及版本 smoke；有镜像才执行镜像 digest 与签名验收。预检只确认 registry token 存在，不宣称权限已经实际验证。

正式 Tag 和 Release 单独授权；维护者负责启动或明确指定发布者。禁止覆盖历史 Tag、重复发行、跳过门禁或将演练称为正式发行。下游适配器/客户端使用正式 registry 版本独立验收，不形成循环发布依赖。

详细贡献和命令入口见 [DEVELOPMENT.md](../../DEVELOPMENT.md)，历史发布工程证据见 [46](../46-v014-release-convergence.md)、[47](../47-v014-release-preflight.md)、[48](../48-v0141-post-release-stabilization.md)。
