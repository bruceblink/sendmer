# 03 工程验收、合并与发布

[返回主线索引](../MAINLINE.md)

## 切片执行

1. 以实际远端 main、开放 PR、最新 CI 和本索引为事实来源。一次只推进一个主线切片；先定义范围、适用门禁、退出条件和回退边界。
2. 优先低成本本地格式、语法、编译及精确测试，尽早发现确定性编译错误。适用时执行以下命令；本地缺依赖或权限必须如实记录，不能用旧二进制或静态检查冒充完整运行结果。
3. 代码候选独立 PR，普通设计/代码审查必须通过。保留原有 CI 及专项门禁，不以复跑通过宣称历史缺陷已修复。
4. 核对准确 head/base、未解决审查问题与实际作业和日志；全部适用门禁通过后 Rebase 合并。核对实际 main 和候选 Git Tree，独立主线验收后关闭切片。只删除已合并且未被其他提交移动的分支；缺权限则记录。
5. 纯文档改动不增加代码矩阵运行；沿用当前路径过滤，检查链接、完整性和 diff。不能以文档方式绕过代码候选门禁。

```sh
cargo fmt --all -- --check
cargo check --locked --workspace --all-features --bins --tests --examples
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-features --bins --tests --examples
```

涉及公开 API 增加 rustdoc、示例、兼容与迁移；涉及 CLI/安装器/workflow 增加参数、原生 smoke、actionlint 和相应发行契约。代码规模保持文件 600 行 / 函数 120 行的现行门禁及自测，MSRV 1.91、默认与最小 feature 合同不变。

## 当前必须保留的验收

- 常规 CI 20 个作业：五平台 stable/beta/nightly、格式/严格 Clippy、依赖特性、MSRV API、workflow/版本/资产/安装器合同等，以实际工作流为准。
- 适用 PAKE CI 4 个作业；保留密码向量、真实协商、批准、终态、脱敏与生产适配器组合。普通设计审查不等同独立第三方密码审计，不恢复已取消的独立自动审查等待门禁。
- Linux GNU stable/nightly 签名恢复各五次专项、各两次全量并行 CLI；Linux ARM64 GNU nightly 与 Windows GNU nightly 导出取消各十次；Windows MSVC beta 撤销 Ticket 五次。
- stable 五目标原生缺失范围观测、原生交互/控制台、版本 smoke；Linux GNU stable 独立 QUIC 三场景。禁止以旧证据代替当前必执行步骤。
- A13.1-B 候选新增独立 discovery 包的格式、Clippy、MSRV 单测及 Linux GNU stable 实际隔离 multicast 步骤，复用现有作业，不增加矩阵。通过后保留该门禁；其他平台的网络适配尚未验收，不将 portable codec 测试写成 socket 验收。
- 适用原生资源基准只在相关路径或显式 dispatch 执行。真实 relay、物理网络与大规模实验显式 opt-in；不能对不适用的环境声称通过。

## 版本与发行

v0.14.x 是维护与验证基线；v0.15.0（发现适配）、v0.16.0（目录邀请）、v0.17.0（文本与批量）是建议范围，不冻结版本号或发布日期。实际版本依据公开接口、协议兼容性和产品改动确定；测试/文档变更不单独要求发行。

[Release 发布规范](../RELEASE.md) 是具体发行流程的唯一规范；[部署与安装手册](../DEPLOYMENT.md) 定义交付验收，[变更日志](../../CHANGELOG.md) 是面向用户的版本记录。发行前同步根及独立锁文件、双语 README、CHANGELOG、候选发行说明、部署说明及正式/演练目标矩阵。版本准备 PR 通过候选审查与适用 CI 后 Rebase；最终 main SHA 的普通 CI、PAKE、五目标无上传演练、crate dry-run 与 trusted-main 配置预检全部成功后，才可创建正式 Tag。任何缺失、跳过、失败、取消或 SHA 不一致均阻塞。纯文档路径过滤不适用于版本准备，因为 Cargo.toml 和锁文件实际变更必须触发对应门禁。正式流程保留 immutable Release、归档校验、Sigstore、SBOM、provenance、实际安装及版本 smoke；有镜像才执行镜像 digest 与签名验收。预检只确认 registry token 存在，不宣称权限已经实际验证。

正式 Tag 和 Release 单独授权；维护者负责启动或明确指定发布者。禁止覆盖历史 Tag、重复发行、跳过门禁或将演练称为正式发行。下游适配器/客户端使用正式 registry 版本独立验收，不形成循环发布依赖。

详细贡献和命令入口见 [DEVELOPMENT.md](../../DEVELOPMENT.md)，历史发布工程证据见 [46](../46-v014-release-convergence.md)、[47](../47-v014-release-preflight.md)、[48](../48-v0141-post-release-stabilization.md)。
