# E13.1-A6 v0.14.0 根 Cargo 包正式 CLI 集成

状态：v0.14.0 发行候选；尚未冻结协议或发布。
基线：PR #41 第五个远端提交 e56255a4b471c23a1c672b0c9a0d80c97abed97b。

## 1. 包结构与特性边界

根包不依赖独立 sendmer-invitation crate。根二进制直接编译
shared/invitation/adapter 与 shared/invitation/cli 下的单一实现。
邀请模块属于不可被其他 Rust crate 导入的二进制 crate，不扩展
sendmer 库的公开密码学或控制 API。独立适配器继续通过薄 facade
编译同一源码，原 core-transfer 特性名作为 invitation 的兼容别名保留。

根 invitation 特性显式启用 cli、manifest、persistent-recovery、
原 crossterm 及已验证的十个密码学/随机数依赖。
default 仍为 cli；根默认与最小图不启用 argon2、Pakery 或独立候选包，
正式 all-features 发行构建包含 invitation。
Cargo 特性是包级别：选择 invitation 也会解析新增依赖，
但共享邀请实现仅编译于二进制，不作为库的新稳定 API。
非默认特性须显式选择 invitation 或 all-features，不能误称最小构建具备该能力。

Cargo.lock 保留候选库所用版本；crypto-bigint 0.7.12 要求 ctutils
至少 0.4.8，因此根 ctutils 0.4.3 更新为候选已用的 0.4.9。
其他无关的 solver 升级（包括要求 Rust 1.95 的 generator/Windows 依赖）
已回退。独立候选和旧 PAKE 原型的锁文件未变。
测试 profile 的 Argon2/Blake2 opt-level=2 与原候选一致，不降低 KSF 参数。

## 2. 命令分发及操作

从当前开发源码构建（非正式发行版本）：

    cargo build --locked --features invitation --bin sendmer

查看帮助：

    sendmer invite --help

发送方与接收方分别使用真实终端。例如本机回环 smoke：

    sendmer invite send 127.0.0.1:0 ./payload.bin 1048576 1048576 300 --direct
    sendmer invite receive <REMOTE_IP:PORT> <TRUSTED_PIN_HEX> <OUTPUT_DIR> 1048576 --direct

端口 0 仅允许发送方；接收方使用发送方显示的实际地址和端口。
完整 pin 必须经独立可信渠道核对；六词只在本地提示后隐藏输入。
双方必须查看实际文件字节数、TM1 根哈希及认证对端指纹并明确输入 ALLOW。
不接受自动批准、命令行口令、裸 Ticket 或重定向终端。
保留 A4 固定退出码 0/2/3/4/5/130 和实际 Core 结算语义。

邀请分发先于旧 CLI 的 Tokio runtime、tracing 和在线更新检查，
避免嵌套 runtime 或记录秘密。原 send、receive/recv、cache、help、
version 行为保持；公开 Args/Commands 类型不新增 enum variant，
根帮助在 invitation 启用时提示 sendmer invite --help。
不启用该特性时直接返回退出码 2 和固定错误，不回显参数。
不改变现有直接 Ticket、目录、配额、缓存、限速或取消的生产路径。
当前新邀请仍为一次性单文件交付；新签名恢复授权另行实现。

## 3. 打包与许可

所有共享源码、字节精确词表和原 NOTICE 随根 crates.io 源码包打包。
根 Cargo 包不含独立候选 Cargo 包，也不含非 registry 路径依赖。
命令帮助直接包含共享 NOTICE，正式 Release 的 BUILD-METADATA.txt
保留原三项标识，新增 wordlist_notice 键，值为同一 NOTICE 的单行文本。
安装器原样保存构建元数据；归档依旧仅包含目标二进制和 BUILD-METADATA.txt。
不改变 checksum、Sigstore、provenance、SBOM 文件成员及安装契约。
发行质量门禁使用 cargo package --locked --all-features 实际验证源码包；
将来授权发布时 cargo publish --locked --all-features。
本切片不执行 publish，不创建 tag 或 release。

## 4. 验收

根正式二进制新增进程测试覆盖旧命令帮助、邀请帮助与署名、
关闭特性时拒绝、参数错误不回显秘密以及双方非交互拒绝。
原 CLI 候选 PTY fixture 支持命令前缀 invite，复用真实普通/空文件、
双方拒绝、错误 pin/口令、外部中断、期限和终端状态恢复。
稳定 Linux/macOS CI 在根二进制运行此 fixture；
五个原生 release binary smoke 增加 invite --help。
Windows 原生参数/进程回归由现有全特性测试矩阵执行，
真实 Windows 控制台操作仍待专门验收。

    cargo test --locked --features invitation --bin sendmer --test invitation_cli
    python3 adapters/invitation/tests/cli_pty.py target/debug/sendmer invite
    cargo test --locked --test invitation_cli
    cargo check --locked --no-default-features --lib
    cargo clippy --locked --features invitation --bin sendmer --test invitation_cli -- -D warnings
    cargo package --locked --all-features

仍需新准确 head 的完整 CI、代码和安全评审、真实跨设备及弱网、
新签名恢复许可和撤销组合、实际所有发行目标和发布演练。

## 5. Sprite 实际验收（2026-12-09）

Linux x86_64，Rust 1.99.1。根 invitation 特性真实二进制编译链接通过，
严格根二进制及进程测试 Clippy 通过；首次公开二进制模块首段注释过长，
已改为短首段及独立说明，不添加 lint 忽略。最终根二进制测试 97 通过、
0 失败、1 项子进程专用忽略入口（实际六个独立接收子进程均运行通过）；
根 CLI 进程测试 4/4。正式 sendmer invite 的真实双终端 smoke 全通过：
普通/空文件内容匹配，双方拒绝、错 pin/口令、中断、过期、隐藏输入和终端恢复。

默认与最小特性依赖树无 Pakery/Argon2；invitation 图无独立适配器包和
test-utils。Rust 1.91.0 锁文件解析通过，独立候选和旧 PAKE 锁文件仍可解析。
实际 cargo package --offline --locked --all-features --no-verify
生成 212 文件的 .crate，已解包并核验完整共享实现、原词表 digest、
NOTICE、根特性及无 path 依赖；包内独立清单通过 Rust 1.91.0
all-features metadata。不是包内编译验证或 crates.io dry-run。
根与候选 Rustfmt、Actionlint、168 文件规模门禁（600/120）及 5 项自测、
邀请 4 样本/指纹向量、release-version/asset/notes 契约通过。

上一 head 普通 CI 48317468543 已成功，先前 Windows MSVC 恢复范围计数失败
未在该次复验重现，尚无额外请求根因证据。PAKE CI 48317468601
三项成功、macOS job 148350633451 被取消，不能记为完整通过。
本切片提交时根默认特性独立测试/最小实际构建和包内编译验证尚无完成证据；
完整 MSRV、跨平台、新准确 head 普通及 PAKE CI 和审查仍是合并门禁。

日志 SHA-256：
- 根严格 CLI Clippy：e100a9f5dd05bb3ab93c4380b51f0cf511ada7a27016da9fdc68ea23c7ccaa41
- 根二进制及进程测试：bfe9420128e4bfa95f611c32d812ca0fda2444ca1108cb213c6c74dc9d0a2d12
- 实际 PTY：ca1690dd8c3bcf59b5b5f2bfc5a2432930516f1a3e10ec2f0ea062f5a6a9faa0
- release asset 契约：e5e5b69ebdf1a39ca262f1dd9aed893d949eb9459f9ff2fe75a2cb37a1cd914e

追加 PR #41；不等待旧 CI、不合并未验收 head，不创建 Tag/Release。
