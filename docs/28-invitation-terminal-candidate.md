# E13.1-A4 v0.14.0 独立交互式 CLI 候选入口

状态：候选验证入口，不是已安装的正式 sendmer CLI，不冻结生产协议。
基于 PR #41 第三个 head f60270f7f1c6c5458566d34a6814e6ebfab7d8de。
该旧 head 的常规 CI 48287442305 和扩展 PAKE CI 48287442542 已完成且成功。
本切片追加后必须重新以最新准确 head 验收。

## 1. 入口及依赖隔离

独立 adapters/invitation workspace 新增可选 cli-candidate 特性，依赖
core-transfer 与固定版本 crossterm 0.29.0（events/windows）；仅显式启用时
构建 sendmer-invitation-candidate 二进制。默认候选库与仅 Core 组合
不启用终端依赖。根 Cargo.toml、Cargo.lock、现有 send/receive/cache 参数、
根库 API、发行工作流和安装器保持原样。未改变帧、PAKE、Registry、
Core 准备、配额、原子导出、回执或原有直接 Ticket 恢复语义。

新增独立锁文件中的必要终端依赖及 mio 的 log 特性；
首次重新解析引起的无关依赖升级已经回退，保留原有版本和 Rust 1.91 门禁。
由于 Core 与独立适配器目前存在单向依赖，不能直接让根包依赖该适配器
同时保留反向 Core 依赖，否则形成 Cargo 包循环。正式单包集成、包内容、
许可证、版本及发行目标需单独设计和验证；不得把候选二进制改名即发布。

## 2. 实际参数与本地确认

从仓库根目录执行：

    cargo run --locked --manifest-path adapters/invitation/Cargo.toml --features cli-candidate --bin sendmer-invitation-candidate -- send 127.0.0.1:0 ./payload.bin 1048576 1048576 300 --direct

发送方必须显式提供数值监听地址、普通文件路径、非零文件字节上限、
非零导入内存估计预算、1..1800 秒有效期。允许端口 0，由 OS 选择。
拒绝不指定 IP、多播 IP、无效上限和符号链接或目录输入。
可选 --direct 禁用 Core relay，并在 Ticket 内保留地址。
默认使用原 Core relay 设置，不引入自动邀请发现。

发送方在本地终端显示实际监听地址、64 个十六进制字符组成的完整指纹和六词口令；
通过独立可信渠道确认完整指纹。接收方在另一真实终端执行：

    cargo run --locked --manifest-path adapters/invitation/Cargo.toml --features cli-candidate --bin sendmer-invitation-candidate -- receive <REMOTE_IP:PORT> <TRUSTED_PIN_HEX> <OUTPUT_DIR> <MAX_BYTES> --direct

接收方必须提供手工数值地址、非零端口、完整独立可信 pin、本地输出目录和
非零字节上限。不得以首次网络提供的指纹建立信任。
stdin/stdout/stderr 均必须是终端；在启动控制连接、Core 或访问文件前拒绝重定向。
不接受 --code、--yes、环境变量口令或裸 Ticket 等绕过入口；
不回显未知参数值，也不打印远端受控文件名、原始错误链或 Ticket。

接收方口令仅在本地 raw terminal prompt 后输入，最多 256 字节，
使用 Zeroizing 内存；原固定词表规范继续校验。
双方各自查看经过认证的对端指纹、字节数及实际 TM1 根哈希，
必须明确输入大写 ALLOW 并回车；其他输入拒绝，旧的预输入不能授权。
每次提示的本地输入窗口上限为 60 秒，原邀请绝对期限继续由控制层校验。
输入错误、超限、Esc、Ctrl-C（raw 输入期间）、超时、终端模式恢复失败
均不会自动批准。raw mode 通过守卫及显式恢复退出。
口令在发送方显示是有意的本地秘密披露；不保证阻止本地终端录制、
截屏、外部键盘记录、进程强杀后的终端恢复或物理内存取证。

## 3. 实际传输和退出语义

发送 CLI 使用单个 ControlOwner、单个发布、首个接入连接、原真实
prepare_file/confirm/deliver；错误尝试后退出，不增加隐式重试或延长有效期。
接收 CLI 使用原 connect/confirm/receive_file；
仅真实 Core 校验并导出批准文件后签回执。
不安装 tracing subscriber、不输出底层错误数据。
非交互与无效参数的拒绝在任何网络操作之前执行。

外部 SIGINT/Ctrl-C 通过 Tokio signal 触发 owner.close；
等待 blocking owner 与实际 Core worker 结算，不后台遗留故意分离的工作。
raw prompt 内 Ctrl-C 为本地拒绝。底层取消仍为合作式；
不承诺硬实时终止、SIGKILL 清理或召回已交付 bearer Ticket。
实际已提交输出与回执状态分开返回；未证明发送端接受回执不代表输出无效。

退出码：0 为发送方验证回执并完成清理、或接收方提交输出并写出签名回执；
2 参数无效；3 非交互、终端输入不可用或明确拒绝；4 控制、认证、Core
或结算失败；5 接收方已经提交文件但回执未成功送达本地 socket；
130 外部中断且没有已知成功结算，不保证底层清理成功。接收方的 0 不等于远端确认已接收回执。
不依赖错误文案推断 Core 内部终态，不删除已提交输出。

## 4. 验收命令与边界

    cargo fmt --all --manifest-path adapters/invitation/Cargo.toml -- --check
    cargo clippy --locked --manifest-path adapters/invitation/Cargo.toml --features cli-candidate --bin sendmer-invitation-candidate --test cli_candidate -- -D warnings
    cargo test --locked --manifest-path adapters/invitation/Cargo.toml --features cli-candidate --bin sendmer-invitation-candidate --test cli_candidate

真实 POSIX 伪终端烟测（使用上述测试生成的候选二进制）：

    python3 adapters/invitation/tests/cli_pty.py "$CARGO_TARGET_DIR/debug/sendmer-invitation-candidate"

仅回环地址、临时目录、合成内容；脚本不得输出合成口令或终端记录。
覆盖真实普通/空文件、发送拒绝（含旧预输入）、接收拒绝、错误完整 pin、
错误六词、口令无回显、终端属性恢复、外部 SIGINT、期限及隐藏输入取消。
跨平台 CI 增加原生候选参数/进程测试及严格 Clippy；
Linux/macOS 增加真实 POSIX PTY 交付测试。Windows 真实控制台交互尚未验收。
当前没有第二台设备、真实跨网弱网或生产签名恢复许可的验收证据。
独立候选没有新签名恢复授权入口；保留 Core 内建的受限重试。
正式 CLI/打包接缝、恢复与撤销组合、参数安全审查及全部发行门禁继续开放。

## 5. Sprite 实际验收（2026-12-09）

现有 sendmer-shutdown-20261126 Linux x86_64，Rust 1.99.1。
锁定依赖下严格候选 Clippy 通过；实际候选二进制完成编译、链接。
参数与终端单元测试 3/3，跨进程非交互及脱敏测试 2/2。
真实双 POSIX 伪终端测试全部通过：正常文件和空文件内容完全匹配，
发送方旧预输入与明确拒绝、接收方拒绝、错误 pin、错误六词均未导出文件；
接收终端未回显输入口令、所有测试终端属性恢复；外部 SIGINT、过期及
raw prompt Ctrl-C 通过。没有将合成口令或终端记录写入日志。

Rustfmt、Actionlint、165 文件规模门禁（600/120）、5 项门禁自测、
四项邀请设计样本和指纹向量通过。Rust 1.91.0 锁文件 metadata 解析通过，
不等同于实际编译和测试；完整 MSRV、macOS、Windows、根工作区与原
Core/PAKE 回归仍以最新准确 head 的远端 CI 为准。
实测默认候选库及仅 Core 组合依赖树无 crossterm；
cli-candidate 才启用 crossterm 0.29.0。根清单、锁文件、源码、release.yml
及两个安装器均无改动。

日志 SHA-256：
- 严格 CLI Clippy：1ea4a197b22f74a1fba71acacf956a91ed5cbc731d1d7325fd6a91ec7a75200e
- CLI 单元及进程测试：b55eb1cbbe3c01d5caf9cfa34a32fc819e24b57cc44190794fed2c37ba345ddd
- 实际终端烟测：ca1690dd8c3bcf59b5b5f2bfc5a2432930516f1a3e10ec2f0ea062f5a6a9faa0

按原指示追加 PR #41，不等待远端 CI，不合并未验收 head，不创建 Tag/Release。
