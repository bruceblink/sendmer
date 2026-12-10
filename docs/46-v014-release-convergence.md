# E13.1-A11.2 v0.14.0 版本收敛与五目标无上传发行演练

状态：未发布的正式版本候选；等待准确 head 的完整 CI、五目标实际
演练和审查。本阶段不创建远端 Tag、GitHub Release 或 crate。
基线 PR #49 准确 head 1429ecf7fe4a9247e825af1dd5b6274afe70945d，
常规 CI 48497250529 20/20、PAKE CI 48497250539 4/4。
Linux GNU stable job 148982475929、macOS ARM64 stable job
148982476188、Windows GNU stable job 148982475862 实际通过
checked sender close/cancel 文件系统错误测试。Linux 实际独立
QUIC 两场景通过；原 Windows 原生控制台保持通过。
Rebase 合并 main 0eb797d2fc8fbe033cae37d07e9a9d0c2842b178，
Git Tree b54a64371fcaff22e75482013a67e1b5527836f6 一致。

## 1. 最终普通工程安全审查收敛

A9.1-A11.1 已验收证据覆盖原认证与双方批准、签名/重放/期限、
目录隔离、真实资源压力、一次签名恢复、控制 TCP 和 Linux 数据
QUIC 独立故障、实际槽等待、Windows 原生控制台及严格发送结算。
本切片不增加协议能力、不改变生产安全检查或原默认特性；
原候选协议标识保留，不宣称跨版本冻结或独立密码学认证。
继续明确边界：独立可信完整 pin 是必要前提；已交付 bearer Ticket
不能召回；缓存不是加密保险库；不对恶意本地文件系统竞态、
上游吞掉的 store.shutdown 错误、系统级 DoS 或跨设备性能作保证。
Windows/macOS 独立数据断网、真实跨设备和多网络压力仍非本次
实际证据范围；既定范围内 Windows 原生交互、Unix 独立控制及
Linux 独立数据门禁已完成。原工程证据不替代发行验收。

## 2. 版本与说明

将根 Cargo.toml 及根、独立 adapter、原型三个 Cargo.lock 中
本地 sendmer package 版本统一为 0.14.0。
以 tomllib 对修改前后完整锁文件比较，仅该本地 package.version
变化，第三方依赖版本、checksum、feature graph 声明保持不变。
两个独立 publish=false package 仍为 0.1.0。
双语 README 更新固定安装示例，并明确只有目标正式 Release
实际存在后才能使用；正式发行前仍使用 v0.13.0。
补充实际 invitation CLI 用法、可信 pin/短口令/双方批准、恢复条件
与安全边界。新增 docs/RELEASE_NOTES_V0.14.0.md 中英文用户说明。
发行说明生成器可从原正式 tag 或准确 40 hex commit 读取对应
版本说明。未创建 tag 的演练输出明确标记 rehearsal，比较链接
指向真实 commit；原正式 tag 生成路径保留。两种路径均有回归。

## 3. 无上传演练与正式信任边界

新增 .github/workflows/release-rehearsal.yml，只有内容读取权限、
无 OIDC、attestation 写权限、发布凭证、Release/registry 上传。
在同仓库 release/ 分支的候选 PR 或显式 branch dispatch 执行；
从确切 source SHA checkout，拒绝远端版本 tag 或 crate 已存在。
实际使用正式 release.yml 相同五目标、build 命令、元数据、Syft SPDX、
归档、SHA-256、SBOM 丰富及验证步骤。契约测试要求上述步骤逐字
一致（仅替换版本来源），正式发布工作流保持不变。
每一目标要求真实归档二进制、文件级 SHA-1/SHA-256、SPDX 根摘要、
准确版本/目标/source commit/EFF notice；从已检查归档中只将
期望二进制提取至临时目录，实际运行 --version 和 invite --help。
Linux aarch64 musl 使用原 cross 构建及 QEMU 用户态执行烟测，
不是原生 ARM64 性能/文件系统证据；原常规 CI 原生 Linux ARM64
测试继续保留。其他四目标执行实际原生二进制。
独立 Linux job 执行 cargo publish --dry-run --locked --all-features，
不读取发布 token、不实际上传 crate。每个 job 记录实际摘要与结果，
不上传 Actions artifacts 或发行资产。

Cosign 3.1.4 使用一次性本地 key、空 signing-config 和空 trusted-root，
实际签名并验证 archive、SBOM 与 SLSA v1 本地 provenance，
验证真实 source SHA、target、subject digest 和 rehearsal 标记，
并对篡改内容要求验证失败。明确不调用 Fulcio/Rekor/TSA、不使用
正式 GitHub OIDC 身份、不发布 attestation。仅本地证明使用
--insecure-ignore-tlog（因为明确不向日志提交），不在 release.yml
或安装器中使用，不构成真实透明日志或正式信任链的验收。
正式 Tag 身份绑定、keyless Sigstore 和 GitHub provenance 只能在
实际授权发布流程完成；不以 rehearsal key 或 synthetic proof
替代正式证明，不让正式安装器接受该 rehearsal 信任根。
无上传演练仅验证真实归档提取执行和现有安装器契约；
正式安装器的完整真实签名验证与实际安装仍须在正式资产生成后验收。
当前不提前改正式发布逻辑或放宽任何生产信任要求。

## 4. 本地实际验收与远端门禁

Sprite Linux x86_64：
- 依赖锁完整解析比较，根及三个工作区版本一致性契约通过；
  cargo metadata --locked --offline --no-deps 三工作区成功，
  根 0.14.0，两个独立 package 各 0.1.0。
- 正式 release-version、release-assets、release-notes、
  no-publication rehearsal workflow/归档契约通过；
  五目标 synthetic tar/zip 验证与错误 source、checksum、SBOM 拒绝通过。
  合成可执行 fixture 实际提取至临时路径后运行版本与帮助检查成功；
  不是当前生产二进制运行证据。
- 按原安装器固定 SHA-256 校验下载的 Cosign v3.1.4，
  在无网络 namespace 内实际运行 rehearsal trust 脚本：真实 archive
  签名、SBOM 签名、SLSA v1 本地 attestation 验证及三项篡改拒绝通过。
  输入是本地合成资产，不是五目标当前 release binary；
  无透明日志、正式 OIDC/发布凭证或外部证明上传。
- actionlint v1.7.12 实际通过；根/adapter/原型 Rustfmt、
  186 文件规模门禁（600/120）、五项门禁自测、协议样本及指纹、
  git diff --check 通过。

既有 Sprite 共享依赖 I/O 阻塞仍限制完整本地构建；本轮不重复
无效长时间编译。当前候选必须通过常规 CI 20/20、PAKE CI 4/4
及新增无上传演练的 context、五目标 build、crate dry-run、result
全部 8 个作业，才进入后续发行授权流程。
先前只读查询：远端 v0.14.0 tag 不存在，crates.io 0.14.0 HTTP 404；
immutable releases 管理接口无权限，仍需有权核验。不得凭旧发行
状态猜测配置，不提前创建 tag 或 release。完成候选验收后仍需
正式发行授权与实际正式资产证明验收。

## 5. 首轮实际发行演练及 Windows 元数据修复（2026-12-10）

PR #50 首个准确 head 77e349d593daa8f0dd7384bf7be0d657152becc2：
普通 CI 48501392196 20/20、PAKE CI 48501392253 4/4 成功。
无上传演练 48501392495 为 5/8 成功：来源、crate dry-run 及三个
非 Windows 实际发行目标通过；两个 Windows 归档验收及汇总门禁失败。
实际 crate 打包 243 files、2.1 MiB、605.8 KiB compressed，
job 148996454066 成功编译发行包并按 dry-run 中止上传。
job 148996293677 的无 tag 精确 source 及版本/说明/资产契约通过。
实际三个成功目标（archive SHA-256）：
- Linux x86_64 musl，job 148996453832，native：
  fbe78ba5a4a8479de795672cd02c33be69fad7e73e551c00967a6ab0387cbc22。
- Linux aarch64 musl，job 148996453921，cross+QEMU：
  5c42b103f9bcdebb68653528a1f445b6686c309540d08f25fae4188eeb298259。
- macOS ARM64，job 148996453902，native：
  314e48e3b059422401e3e461aae4b50011da0d27cc662d26eeeb670a9a7e1116。
三者真实归档、版本/帮助、SPDX、临时本地 Cosign 签名与 provenance
及篡改拒绝均通过；无 Actions artifacts 上传。
Windows MSVC job 148996453820 与 GNU job 148996453941 已完成
实际 build、ZIP、SHA-256 与 SBOM，但均在 BUILD-METADATA.txt
的完整单行 wordlist_notice 断言失败，不能算发行目标通过。
本地执行原正式打包命令并使用 CRLF NOTICE，实际观测 13 个残留 CR、
17 个逻辑行，复现完全相同的断言失败。两套打包流程原仅替换 LF，
未去除 CR，Windows Git checkout 的 CRLF 因此可破坏记录边界。
此问题属于共享发行打包契约，非生产 CLI、协议或签名机制故障。

最小修复：正式 release.yml 与 release-rehearsal.yml 的同一
wordlist_notice 命令先移除 CR 再将 LF 转为单个空格。
保持原完整说明、源/目标/版本、归档名、SHA-256、SBOM 与正式
身份签名要求，不更改安装器。演练归档检查强化为整个 4 行 LF
BUILD-METADATA.txt 与当前准确 source 的完整 NOTICE 字节一致。
新增回归直接执行两套 workflow 原实际 metadata shell 命令，
分别输入 LF/CRLF NOTICE，共四种组合要求结果完全一致、无 CR、
恰好四行；五目标 synthetic archive 测试新增完整 attribution
断言，即使 archive、checksum、SBOM 自洽，只有版权方名也必须拒绝。
本地上述测试、原版本/发行说明/发行资产、actionlint v1.7.12、
Rustfmt、186 文件规模/协议向量及 git diff --check 通过。
最新准确 head 仍须三套全量 CI，旧 head 成功的构建摘要不代替新 head。

额外只读核验：授权 GitHub GET 确认最新正式 v0.13.0 为
immutable=true，30 个正式资产均有 digest；v0.14.0 Release 不存在。
未修改的 install.sh 在 Sprite 私有 HOME/TMPDIR/install 目录
实际下载并验证旧正式 archive、SBOM、provenance 后成功安装，
sendmer --version=0.13.0，metadata source_commit
198d65046f6a2b1869a577b88def3a5e330a6d06；随后清理测试目录。
这是历史正式安装兼容性基线，非 v0.14.0 安装证据。
仓库级 immutable-releases endpoint 仍不在授权 connector 可读范围，
release.yml 的 RELEASE_ADMIN_TOKEN administration:read 原门禁保留。
未创建 Tag、Release、crate 或发布证明；不提前合并失败 head。
