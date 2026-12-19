# sendmer Release 发布规范

状态：现行流程规范。适用于 GitHub Release、crates.io 和未来明确纳入发行范围的镜像。
[主线开发计划](MAINLINE.md) · [工程验收规则](plan/03-quality-and-release.md) ·
[变更日志](../CHANGELOG.md) · [部署与安装手册](DEPLOYMENT.md)

## 1. 状态、责任与版本

按顺序执行：研发未发行 → 版本准备 PR → 候选审查及 CI → Rebase 合并 →
最终 main SHA 验收及无上传演练 → 正式 Tag → Quality Gate → Draft Release → 构建及信任材料 →
不可变正式 Release → crate 发布 → 独立交付核验。

- 维护者明确指定本次版本范围和唯一发布者。遵循 SemVer；0.x 的公开 API、协议或默认值不兼容变更必须明确记录迁移边界。测试、文档或尚未退出的研发阶段不自动触发发行。
- 当前正式基线为 v0.14.1；下一版本由主线实际验收及产品范围决定。未确定版本时保持 Unreleased，不修改版本号。
- 版本准备分支命名为 `release/vX.Y.Z`，正式 Tag 为 `vX.Y.Z`。禁止在版本准备、候选演练和 CI 等待期间创建该正式 Tag（包括本地）。
- 任何缺失、失败、取消、跳过、旧提交成功、SHA 不匹配、未解决审查问题或并行发布者均阻塞正式 Tag。禁止强制改写、删除再建历史 Tag、覆盖不可变 Release 或重复发布同一 crate 版本。

## 2. 版本准备提交

在独立 PR 中原子同步以下内容：

1. 根 `Cargo.toml`、根 `Cargo.lock`、`adapters/invitation/Cargo.lock` 与 `tests/pake-prototype/Cargo.lock` 的 sendmer 版本；只修改本次明确需要的依赖。
2. `README.md`、`README_ZH.md`、`CHANGELOG.md`、`docs/RELEASE_NOTES_VX.Y.Z.md`、`docs/DEPLOYMENT.md` 与主线计划。README 的脚本和 Cargo 示例统一固定候选版本，并明确标为尚未发布的候选；不得把未验证能力写为已交付。发布事实以公开 Release 为准。
3. Changelog 中本次范围进入明确标记待发布的版本节；其余仍留在 Unreleased。发行说明包含 Added/Changed/Fixed/Security/兼容性、验证范围和已知限制；没有变更的分类可省略。正式发布后通过独立文档提交更新状态及实际日期、证据链接；不为此移动 Tag。候选 Tag 上的文档应明确其安装命令以对应公开不可变 Release 已存在为使用前提。
4. 正式与演练的四目标矩阵、安装器和资产命名一致。未来 Release 固定使用 Linux x86_64 musl (`x86_64-unknown-linux-musl`)、Linux ARM64 musl (`aarch64-unknown-linux-musl`)、macOS ARM64 (`aarch64-apple-darwin`) 和 Windows x86_64 MSVC (`x86_64-pc-windows-msvc`)。v0.14.1 的既有资产仍按其实际五目标发行记录核验，不重写或重发。检查依赖、代码大小、workflow、release-version、release-assets、release-notes、release-rehearsal、最小/默认/全功能、API、原生 smoke 和适用专项。
5. 检查计划的阶段退出、未解决缺陷、兼容边界、授权。没有新版本范围或尚有阻塞时停止版本准备。只读核对远端 Tag、Release（含 Draft）及 registry 不存在冲突。

## 3. 正式 Tag 前的强制门禁

`release-rehearsal.yml` 在同仓库 release/ PR 上执行只读、无 Tag、无上传演练。要求准确 release/ 候选的全量普通 CI、全量 PAKE CI、演练及审查通过。Rebase 合并后记录准确 main commit 和 Git Tree。即使 Tree 相同，也不能把候选 SHA 的 CI 当作最终 main SHA 的 CI。

在最终 main SHA 上必须取得以下四项独立、实际成功的证据：

- `ci.yml`：在准确 main 上显式 workflow_dispatch，全量常规 17 个作业成功。日常 push 的 8 个作业不能替代全量发行门禁。
- `pake-prototype.yml`：在同一准确 main 上显式 workflow_dispatch，全量 PAKE 4 个作业成功，包含独立工作区、密码向量、MSRV、Core 组合及原生终端。日常 Linux 单作业不能替代。
- `release-rehearsal.yml`：在 main 上手动 dispatch；准确 SHA、未发布版本、四目标构建与资产/本地临时信任验收、crate publish dry-run、最终汇总均成功。临时信任不等于正式 Sigstore 证书。
- `release-preflight.yml`：可信 main 上的配置预检实际成功。确认 immutable releases 与所需凭证存在；不得把 token 存在解释为 registry 发布权限已验证。

版本准备修改 Cargo.toml 与锁文件，不能通过纯文档路径过滤跳过 CI。需要手动触发全量 CI、只读演练及预检时，先确认 main 未移动：

```bash
set -euo pipefail
git fetch origin main --tags
SOURCE="$(git rev-parse origin/main)"
test "$(git rev-parse HEAD)" = "$SOURCE"
test -z "$(git status --porcelain)"
gh workflow run ci.yml --ref main
gh workflow run pake-prototype.yml --ref main
gh workflow run release-rehearsal.yml --ref main
gh workflow run release-preflight.yml --ref main
```

记录每个实际 run ID。以下命令用于查询，不会创建 Tag 或 Release：

```bash
for workflow in ci.yml pake-prototype.yml release-rehearsal.yml release-preflight.yml; do
  gh run list --workflow "$workflow" --branch main --commit "$SOURCE" \
    --json databaseId,headSha,event,status,conclusion,url
done
```

对选定的每个 run 使用 `gh run view RUN_ID --json headSha,event,status,conclusion,jobs,url`；
逐项确认 workflow、main、准确 SHA、触发方式、完成状态、成功结论及所有预期作业、适用步骤和测试日志。
没有 run 或只有 skipped 不是成功。正式发布前在 PR 审计记录保存四个链接、版本、SHA、Tree 和发布者。
重新 fetch 并确认 origin/main 仍是已验收 SHA；如果移动，重新确定候选并验收。

## 4. 创建正式 Tag 与发布

完成第 3 节所有门禁、取得本次发布授权后才执行。下面命令中的 VERSION 必须是已验收的新版本，
不能使用历史版本或占位符。先确认本地及远端均无该 Tag、GitHub 无同名冲突 Release、crates.io 返回明确未发布，
且无同版本在途发布。只对已记录的 SOURCE 创建附注 Tag，优先使用维护者已配置的 Git 签名密钥（有签名策略时必须满足）。

以下为发布者在完成审计后执行的 Bash 示例。要求已设置 VERSION 和 SOURCE；同时将四个已审查的成功运行 ID
分别设置为 CI_RUN、PAKE_RUN、REHEARSAL_RUN 和 PREFLIGHT_RUN。任何命令失败时退出当前子 shell；
不要逐行跳过错误后继续。

```bash
(
  set -euo pipefail
  : "${VERSION:?}" "${SOURCE:?}" "${CI_RUN:?}" "${PAKE_RUN:?}"
  : "${REHEARSAL_RUN:?}" "${PREFLIGHT_RUN:?}"
  REPO=bruceblink/sendmer
  [[ "$VERSION" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]
  git fetch origin main --tags
  test "$(git rev-parse origin/main)" = "$SOURCE"
  test "$(git rev-parse HEAD)" = "$SOURCE"
  test -z "$(git status --porcelain)"
  CARGO_VERSION="$(python3 -c 'import pathlib,tomllib; print(tomllib.loads(pathlib.Path("Cargo.toml").read_text())["package"]["version"])')"
  test "$VERSION" = "v$CARGO_VERSION"

  verify_run() {
    local id="$1" workflow="$2" event="$3"
    gh api "repos/$REPO/actions/runs/$id" | jq -e \
      --arg sha "$SOURCE" --arg path ".github/workflows/$workflow" \
      --arg event "$event" '
        .head_sha == $sha and .head_branch == "main" and
        (.path == $path or .path == ($path + "@refs/heads/main")) and
        (.event == $event or ($event == "preflight" and
          (.event == "push" or .event == "workflow_dispatch"))) and
        .status == "completed" and .conclusion == "success"
      ' >/dev/null
  }
  verify_run "$CI_RUN" ci.yml workflow_dispatch
  verify_run "$PAKE_RUN" pake-prototype.yml workflow_dispatch
  verify_run "$REHEARSAL_RUN" release-rehearsal.yml workflow_dispatch
  verify_run "$PREFLIGHT_RUN" release-preflight.yml preflight

  verify_full_jobs() {
    local id="$1" expected="$2"
    gh api "repos/$REPO/actions/runs/$id/jobs?per_page=100" | jq -e \
      --argjson expected "$expected" '
        .total_count == $expected and (.jobs | length) == $expected and
        all(.jobs[]; .status == "completed" and .conclusion == "success")
      ' >/dev/null
  }
  verify_full_jobs "$CI_RUN" 17
  verify_full_jobs "$PAKE_RUN" 4

  remote_tag="$(git ls-remote --tags origin "refs/tags/$VERSION")"
  test -z "$remote_tag"
  test -z "$(git tag --list "$VERSION")"
  releases="$(gh api --paginate "repos/$REPO/releases?per_page=100" \
    --jq '.[] | .tag_name')"
  if grep -Fxq "$VERSION" <<<"$releases"; then exit 1; fi
  crate_status="$(curl --connect-timeout 10 --max-time 30 -sS -o /dev/null \
    -w '%{http_code}' -H 'User-Agent: sendmer-release-check' \
    "https://crates.io/api/v1/crates/sendmer/$CARGO_VERSION")"
  test "$crate_status" = 404
  git fetch origin main --tags
  test "$(git rev-parse origin/main)" = "$SOURCE"
  git tag -a "$VERSION" "$SOURCE" -m "Release $VERSION"
  test "$(git rev-parse "$VERSION^{commit}")" = "$SOURCE"
  git push origin "refs/tags/$VERSION"
)
```

该示例复查所选运行的元数据以及全量 CI/PAKE 作业数量和成功结论，不替代第 3 节对适用步骤和实际日志的审查。
使用之前须确认 origin 指向本仓库，并确保没有其他发布者在途；不使用 force。

若 Git 签名是必需策略，将 `git tag -a` 替换为 `git tag -s` 并在 push 前运行
`git verify-tag "$VERSION"`。Git Tag 签名和二进制 Sigstore 签名是不同信任边界。

当前正式 `release.yml` 在 Tag push 后再次执行 Quality Gate，解析 Tag、校验 Cargo 版本，
然后创建匹配 commit 的 Draft、构建四目标、生成/核验归档 SHA-256、SPDX SBOM、
归档及 SBOM 的 Sigstore 签名、GitHub SLSA provenance。所有四组信任资产齐全才发布不可变 Release；
随后执行 crates.io 发布。不能用事后 Quality Gate 代替第 3 节的事前门禁。
本规范的正式 Tag 创建前检查由发布者执行并留证；现有工作流尚不自动限制拥有 Tag 写权限的主体创建 Tag。

## 5. 发布后独立验收

发行任务成功不等同独立验收成功。按 [部署与安装手册](DEPLOYMENT.md) 执行：

- 核对远端 Tag 解引用 SHA、Release commit 标记、公开非 Draft 非预发布、immutable=true、发行工作流及 registry 版本。
- 核对四个目标各六项资产，共 24 项；下载后核验 SHA-256、归档与 SBOM 签名、OIDC issuer、
  精确仓库/工作流/Tag 身份、SLSA provenance、BUILD-METADATA.txt 与实际二进制版本。独立保存证据。
- 以目标原生环境运行固定版本安装器、`sendmer --version`、`sendmer --help` 及适用 smoke。
  无法实际执行的目标标记待验证；不可写为通过。
- 当前项目正式发行没有容器镜像。如未来发行包含镜像，记录 registry/repository、平台 manifest 与不可变 digest，
  按 digest 拉取及 smoke，核验 Cosign 签名、SBOM、provenance 与 SOURCE 一致，再检查正式版本标签解析到该 digest。
  不以浮动 latest 或单纯 build 成功替代镜像验收。

## 6. 故障与回退

Tag 前失败：修复版本准备 PR / main，重新验收新 SHA；不创建正式 Tag。
Tag 后、公开发布前失败：保留该 Tag 和 Draft，核查同一 SHA、资产 digest、凭证与流水线日志；
仅在确认幂等和同一来源时重试，绝不覆盖不同 digest 的已上传资产。
正式 Release 已发布但 crate 或独立验收失败：记录部分交付和风险，按实际失败点处理；
已公开不可变 Release 不重写，必要时采用新修复版本。消费者回退到已验证旧版本。
遗留 v0.14.0 Draft 和历史 Tag 不作为自动恢复对象。

每次发布留证：版本、批准者/发布者、准备 PR、候选/最终 main SHA 与 Tree、四项 Tag 前 CI 链接、
Tag SHA、发行 workflow、Release URL/immutable、四目标资产摘要与签名/attestation 核验、
registry 回读、原生安装 smoke、镜像（如有）、未验证项与结论。
