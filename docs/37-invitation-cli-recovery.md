# E13.1-A8 v0.14.0 正式 CLI 显式签名恢复选项

状态：未发布的发行候选；最新准确 head CI 是合并门禁。
基线 PR #41 head e260c0dd3f14f531bbbb2e475a4a9924a0628178。
该 head 常规 CI 48468231404 20/20、PAKE CI 48468231389 4/4 全部通过。
Linux GNU stable job 148885599467 明确执行并通过生产 Worker 恢复、
恢复期间定向撤销及迟到 Used 撤销测试，根二进制 110 项通过、
4 项子进程专用忽略。该证据不替代本次 CLI 新增回归。

## 1. 本地显式选择与参数契约

现有 sendmer invite send / receive 的位置参数和默认行为保持。
发送方新增 --allow-resume，允许原已批准的单文件交付在原连接上
接受一个有效签名 ResumeRequest。接收方新增 --resume，必须同时提供
--cache-dir <ABSOLUTE_DIR> 与 --download-idle-timeout-ms <MS>，
且原 OUTPUT_DIR 必须为绝对路径。两角色的新增选项不可混用。
尾部选项与原 --direct 可以任意排序，每项最多出现一次。
拒绝未知、重复、缺值、缺少配套参数、相对恢复路径和非法超时。
恢复空闲超时的本地 CLI 范围为 1000..60000 毫秒，包含端点；
此范围仅为本轮 CLI 参数选择，不是协议字段或生产默认超时变更。
绝对邀请 TTL 不延长，原 Core metadata 重试和资源配额不变。
恢复模式每个 checked receive 的 data download_retry_limit 为 1；
没有签名 Grant 时，不通过第二次 Core 或内部额外 data 重试绕过许可。
未选择恢复时仍使用原 ReceiveOptions 默认值，不创建持久缓存，
也不发起新签名恢复请求。

示例（从本开发源码构建的候选二进制，并非已发布 v0.14.0）：

    cargo build --locked --features invitation --bin sendmer

发送：

    sendmer invite send 127.0.0.1:0 ./payload.bin 1048576 1048576 300 --direct --allow-resume

接收（用实际可信地址、完整 pin 和本机绝对路径替换占位符）：

    sendmer invite receive <REMOTE_IP:PORT> <TRUSTED_PIN_HEX> <ABS_OUTPUT_DIR> 1048576 --direct --resume --cache-dir <ABS_CACHE_DIR> --download-idle-timeout-ms 10000

Windows 使用本机绝对路径，例如 C:/sendmer-output 和 C:/sendmer-cache；
路径参数包含空格时须由调用者进行 shell 引号处理。两个恢复路径应选择
可信、由接收者控制的本地目录。两端独立决定是否启用恢复；
只有实际需要恢复时才交换原 Request/Grant，并由发送端明确允许。
仅一端启用不妨碍首次正常交付，也不代表对端同意了恢复。

## 2. 真实 CLI 接缝与隐私

发送方在原实际 prepare_file 和双方确认后，按本地 flag 选择
deliver() 或 deliver_with_resume()。
接收方在本地认证之前以 ReceiveCacheOptions.validate 校验已有缓存根；
不创建目录、不访问远端。无效缓存根以原 Usage 退出码 2 拒绝，
非交互仍先以退出码 3 拒绝。只有原授权成功后才由真实 Core 打开缓存。
接收方按本地设置选择 receive_file() 或 receive_file_with_resume()；
不改变任何恢复资格、签名验证、回执或资源所有权规则。
不提供裸 Ticket 输入、口令参数、自动授权、环境变量恢复绕过或新协议字段。

双方原隐藏终端确认在 ALLOW 提示前显示各自实际本地恢复策略；
接收者启用时明确提醒失败或取消可保留已验证文件数据。
不回显本地路径、原始错误或远端控制的字段。现有 cache TTL 为七天，
由既有 cache-prune 逻辑处理，不保证到期即自动删除；
持久缓存不是加密保险库，不应选择不可信共享位置。
保留已导出文件但 Receipt 失败的退出码 5 和其他固定退出语义。
现有正式发行版仍为 v0.13.0，不修改稳定 README 的安装示例或发布版本。

## 3. 验收用例及实际状态

共享参数解析模块独立使用 Rust 1.91.0 与 1.99.1 编译并执行；
两版本均为 4/4 测试通过。覆盖原地址、完整 pin、明确限额，
默认关闭、角色选项、排序、重复、缺项、绝对路径和超时边界。
独立 1.99.1 Clippy 使用 all/nursery 与 -D warnings 通过。
根/候选/原型 Rustfmt、174 文件规模门禁（600/120）、5 项门禁自测、
4 个协议样本及 1 个指纹向量、Python PTY 脚本语法及 git diff --check 通过。

新增根 CLI 和独立候选二进制进程测试覆盖帮助、无效配置及非交互
拒绝，禁止回显秘密或创建输出/缓存。原 POSIX 双终端 smoke 复用同一
脚本，对根正式入口与独立候选分别运行：双方启用的普通和空文件、
仅发送方启用、仅接收方启用、双方分别拒绝、非法已有缓存根文件。
检查本地策略提示、认证和同意前无缓存创建、实际输出内容、
成功后的缓存条目清理及终端恢复。保留原拒绝、错误 pin/口令、
中断、过期和旧默认正常交付测试。

Sprite 本地整包 Cargo Clippy 仍受共享依赖文件系统 I/O 阻塞，
本轮未取得新整包编译、进程及 PTY 的实际运行结果；
以最新准确 head 的普通 CI、PAKE CI 和审查为门禁。
新增 PTY 正常交付用例本身不强制触发签名恢复；首次真实失败、有效 Grant
及第二次 Core 的底层闭环与生产 Worker 故障注入证据来自已通过的 A7.2-A7.6。
正式 CLI 双终端故障恢复与拒绝许可的独立专项证据仍待补齐。
Windows 原生控制台交互、生产弱网压力、安全审查及正式发行演练继续开放。
不提前冻结协议、合并未验收 head、创建 Tag 或 Release。

    cargo test --locked --features invitation --bin sendmer --test invitation_cli
    cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
    python3 adapters/invitation/tests/cli_pty.py target/debug/sendmer invite
    cargo test --locked --manifest-path adapters/invitation/Cargo.toml --features cli-candidate --all-targets

## 4. 最终 A8 验收与主线合并（2026-12-10）

PR #41 的准确 head 1bd7f3c485230ad00f1e596aae3794c63399e72c
已通过普通 CI 48470159052 全部 20 项及 PAKE CI 48470159231 全部 4 项。
Linux GNU stable job 148892056997 的实际日志验证正式 CLI 普通、空文件、
双方及单方恢复选择、拒绝授权、非法缓存根和实际缓存清理。
Rebase 合并至 main c408da88a69d78386fd2f52b08a3ba557ddc24b1；
Git Tree 13a18a0fb433ab32dbae91e1588b9fd48c0238cc 完全一致。
A8 已验收并合并为开发候选，非 v0.14.0 正式发布。
后续独立实际 CLI 故障专项见 38-invitation-cli-fault-recovery.md。
