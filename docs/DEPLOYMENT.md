# sendmer 部署与安装手册

[英文 README](../README.md) · [中文 README](../README_ZH.md) · [Release 发布规范](RELEASE.md)

## 1. 适用范围与版本

sendmer 是 CLI 和 Rust 库，不需要独立中心控制服务、数据库或容器集群。
当前正式发布 v0.14.1（[不可变 GitHub Release](https://github.com/bruceblink/sendmer/releases/tag/v0.14.1)）。
研发中的目录邀请与发现适配器不属于该版本的生产入口。
只有固定版本对应公开、不可变 Release 且资产通过校验，才用于部署。
本手册的当前版本命令与两个 README 一致；新版准备时同步版本和实际交付范围。

下列归档目标适用于 v0.14.1。后续发行使用四个目标，Windows 资产采用 x86_64 MSVC。见 [Release 发布规范](RELEASE.md)。

v0.14.1 正式归档目标：

- Linux x86_64：`x86_64-unknown-linux-musl`
- Linux ARM64：`aarch64-unknown-linux-musl`
- macOS Apple Silicon：`aarch64-apple-darwin`（原生 ARM64 shell；无 Intel/Rosetta x86_64 资产）
- Windows x86_64 MSVC：`x86_64-pc-windows-msvc`
- Windows x86_64 GNU：`x86_64-pc-windows-gnu`（从 v0.14.1 Release 单独下载，按第 3 节核验后手工安装）

PowerShell 与 Git Bash/MSYS2/Cygwin 中的 shell 安装器均选择 Windows x86_64 MSVC 资产；shell 安装器需要 unzip，不提供 GNU target 选择。

上述是正式资产的 target，不是普通 CI 的 Linux GNU 测试目标。
当前没有正式 Docker/OCI 镜像，镜像验证标记不适用，而非通过。

## 2. 固定版本安装

Linux/macOS（Bash；Git Bash、MSYS2、Cygwin 使用同一脚本，但选择 Windows MSVC 资产）：

```bash
export SENDMER_VERSION=v0.14.1
curl -fsSL https://raw.githubusercontent.com/bruceblink/sendmer/v0.14.1/install.sh | bash
export PATH="$HOME/.sendmer/bin:$PATH"
sendmer --version
sendmer --help
```

Windows PowerShell：

```powershell
$env:SENDMER_VERSION = "v0.14.1"
iwr https://raw.githubusercontent.com/bruceblink/sendmer/v0.14.1/install.ps1 -useb | iex
$env:PATH = "$env:USERPROFILE\.sendmer\bin;$env:PATH"
sendmer --version
sendmer --help
```

固定安装器与发布版本；不默认启用 SENDMER_ALLOW_LATEST。安装器默认使用用户目录，
可通过 SENDMER_INSTALL_DIR 改变安装位置，并相应设置 PATH。
安装前应检查安装器来源及内容；受控部署可先下载到临时目录审核再执行，或从独立验证后的归档提取。
安装器验证归档、SBOM、provenance，下载固定 Cosign 并核对其 SHA-256。
遇到身份、digest、签名或 provenance 错误必须停止，不禁用验证。

从 crates.io 固定源码构建（Rust MSRV 1.91；与预构建二进制的信任路径不同）：

```bash
cargo install sendmer --version 0.14.1 --locked --all-features
sendmer --version
```

## 3. 独立发行资产核验

在有 gh、jq、Cosign、SHA-256 工具的隔离工作目录中执行，使用可信工具来源。
以待验收的正式 Tag 替换下列 VERSION；下面是当前版本及 Linux x86_64 示例。
其他目标使用第 1 节对应文件名，Windows 为 zip，其他为 tar.gz。

```bash
REPO=bruceblink/sendmer
VERSION=v0.14.1
gh release view "$VERSION" --repo "$REPO" \
  --json tagName,isDraft,isPrerelease,isImmutable,body,assets,url
gh release download "$VERSION" --repo "$REPO" \
  --pattern "sendmer-$VERSION-*"
ASSET="sendmer-$VERSION-x86_64-unknown-linux-musl.tar.gz"
sha256sum -c "$ASSET.sha256"
IDENTITY="https://github.com/$REPO/.github/workflows/release.yml@refs/tags/$VERSION"
ISSUER="https://token.actions.githubusercontent.com"
cosign verify-blob "$ASSET" --bundle "$ASSET.sigstore.json" \
  --certificate-identity "$IDENTITY" --certificate-oidc-issuer "$ISSUER"
cosign verify-blob "$ASSET.spdx.json" --bundle "$ASSET.spdx.json.sigstore.json" \
  --certificate-identity "$IDENTITY" --certificate-oidc-issuer "$ISSUER"
gh attestation verify "$ASSET" --repo "$REPO" \
  --bundle "$ASSET.attestation.json" \
  --signer-workflow "$REPO/.github/workflows/release.yml" \
  --source-ref "refs/tags/$VERSION"
```

macOS 用 `shasum -a 256 -c` 替代 sha256sum，Windows 可使用 Get-FileHash 比对 sidecar。
不得只验证 checksum 文件或只看 bundle 存在。对每目标逐项检查六个资产（归档、.sha256、.spdx.json、
.sigstore.json、.spdx.json.sigstore.json、.attestation.json）和 GitHub API 返回的 digest。
检查 SBOM 中二进制文件 SHA-256 与归档内对应文件一致；检查 SLSA provenance 的主体、源仓库、工作流、
Tag、源 commit 与归档一致。检查归档路径安全及 BUILD-METADATA.txt 中的 sendmer_version、
rust_target、source_commit、wordlist_notice。校验 Tag 解引用 commit 与正式 Release notes 的
sendmer-release-commit 标记一致。核对 crates.io 精确版本存在且未 yank。
原生运行 `sendmer --version` 与 Tag 版本一致，不使用 PATH 中旧程序冒充 smoke。

## 4. 使用与运行安全

基本传输：`sendmer send ./my-folder`，在另一端执行发送者输出的
`sendmer receive <ticket>`。先使用临时目录和非敏感文件执行 smoke，比较发送与接收的文件内容；
测试完按 Ctrl+C 停止 sender。不要将 bearer Ticket、短口令、私有路径写入共享日志。
直接 Ticket 与交互式单文件邀请是两种不同的授权方式。邀请按 README 核对独立可信完整指纹、双方明确批准；
控制 TCP 地址必须可达，`--direct` 不提供控制 TCP NAT 穿透。
如需持久缓存，使用由接收者控制且不与输出目录重叠的独立缓存目录。
不把缓存当成加密保险库。最小权限运行；不开放不需要的网络入口。

## 5. 升级、回退与验收记录

升级前核对新版 CHANGELOG、迁移及缓存/协议兼容性；停止活动传输，保留当前已验证版本和配置/缓存，
按新版固定版本安装器执行。确认 PATH 实际执行的是新二进制；验证版本、帮助及受控传输。
失败时停止新版本，重新使用旧版本的固定安装器和已验证资产；不自动删除或迁移接收缓存，不覆盖用户数据。
对每个平台记录实际版本、SHA-256、签名和 attestation 结果、安装/运行结果和证据链接；
缺环境或权限的项目写明待验证。不能将 release build、静态 metadata 或单一平台 smoke 写为全平台安装通过。

本手册不声明本次文档更新已重新下载或实际安装 v0.14.1 的全部资产。
