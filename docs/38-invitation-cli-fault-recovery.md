# E13.1-A8.1 v0.14.0 正式 CLI 故障恢复与本地许可拒绝

状态：新的主线候选，待本切片完整 CI 验收。
A8 的 PR #41 已完成常规 CI 48470159052 20/20、PAKE CI 48470159231 4/4。
准确验收 head 为 1bd7f3c485230ad00f1e596aae3794c63399e72c。
Rebase 合并后的 main 为 c408da88a69d78386fd2f52b08a3ba557ddc24b1，
Git Tree 13a18a0fb433ab32dbae91e1588b9fd48c0238cc 与验收 head 完全一致。
本切片从该 main 开始，不延长已经合并的 PR #41。

## 1. 最小生产接缝

邀请发送方复用既有直接 Ticket CLI 的 --max-upload-rate 参数名和
SendOptions.max_upload_rate_bytes_per_sec，单位为 payload bytes/s。
该选项默认关闭、仅接受一个非零 u64、拒绝重复或缺值，
可与 --direct 和 --allow-resume 一起使用；不改变生产限速实现、
身份认证、配额、Ticket 内容、协议帧或接收端恢复资格。

明确启用 --resume 的接收方增加固定、脱敏的本地 Core 尝试状态：
Started、Completed、Cancelled、Failed，以及真实分类为
Timeout/Transferring/retryable 的 transfer idle timeout。
不打印原始错误、文件名、路径、Ticket、口令或远端提供的文本。
状态输出失败不改变真实 Core 结果；输出不是授权或恢复证据。
未启用恢复的原 CLI 输出保持原行为。

发送方未启用 --allow-resume 时，对原 ResumeRequest 固定长度头仍在
原边界立即拒绝，不读取正文、不验证其签名、不消费或发放 Grant。
内部 ControlError::ResumeDisabled 将该本地拒绝与其他错误帧区分；
正式 CLI 输出固定拒绝提示并保持失败退出码 4。
这不是对任意远端请求已认证或签名有效的声明。
原重复请求、未知帧、伪造签名的拒绝语义保持不变。

## 2. 正式命令的实际故障注入

在原共享 POSIX PTY smoke 中新增两个场景；根正式 sendmer invite 和独立候选
二进制均使用真实发送/接收进程、回环地址、原六词口令和双方真实 ALLOW。
发送 4 MiB + 13 字节合成文件，明确 512 KiB/s 上传上限，
接收端明确绝对输出/缓存路径和 2000 ms idle watchdog。
父进程等到原缓存 advisory snapshot 显示至少 512 KiB 已验证逻辑范围、
至少 1 MiB 未完成时，只暂停本次真实发送进程 4 秒，再恢复原进程。
暂停时间受现有关闭期限约束；快照仅用于故障调度和保留记录核对，
不得替代 A7.2 的实际 store 重开、严格结算及签名恢复证据。
测试需要收到真实 idle timeout 终态，未触发实际失败即不能通过。
不注入虚假 Core 结果、不重写 Ticket、不替换 provider、不增加生产测试开关。

双方允许恢复：
- 真实第一次 Started、idle timeout Failed，随后第二次 Started、Completed；
- 原发送方验证签名 Receipt，两进程退出 0；
- 实际最终文件完全一致，完成缓存条目删除，发送临时目录为空。

发送方不允许恢复：
- 接收端实际第一次 idle timeout Failed，发送端明确拒绝原请求头；
- 两进程退出 4，接收端只有一次 Started，不能出现第二次 Core 或成功回执；
- 无导出文件，保留原失败会话的非完整缓存摘要，发送临时目录为空。

两场景检查接收端不回显口令、终端状态恢复。真实 missing GET 的精确范围、
独立缓存 store 和生产 Worker join 的证据仍由已合并的 A7.2-A7.6 测试提供；
本切片不宣称读取了生产 provider 的实际 GetRequest。
Windows 继续验收参数与进程边界；本次 SIGSTOP/SIGCONT 仅适用于 Unix。
本机回环故障不能替代真实跨设备、跨网络弱网压力验收。

## 3. 验收状态

共享参数模块在 Rust 1.91.0 与 1.99.1 下分别实际编译并执行，均 5/5 通过；
独立 Clippy all/nursery -D warnings 通过。
Rustfmt、175 文件规模门禁、5 项门禁自测、协议样本/指纹向量、
Python PTY 脚本语法和 Git diff --check 通过。
完整本地 Cargo Clippy 再次在 Sprite 共享依赖存储 I/O 等待，超时退出 124，
尚无新增完整二进制及两个故障场景的本地实际运行证据。
最新准确 PR head 的常规 CI、PAKE CI 和代码审查仍为合并门禁。
不提前冻结协议，不修改 Cargo 依赖和锁文件，不创建 Tag 或 Release。

    cargo test --locked --features invitation --bin sendmer --test invitation_cli
    cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
    python3 adapters/invitation/tests/cli_pty.py target/debug/sendmer invite
    cargo test --locked --manifest-path adapters/invitation/Cargo.toml --features cli-candidate --all-targets

后续完成本切片实际故障恢复及拒绝许可验收，再收敛生产协议、安全审查、
Windows 原生控制台和跨平台正式发行演练。


## 4. 最终 A8.1 验收与合并（2026-12-10）

PR #42 准确 head 939b4bc6dbc54da5c3faf5a0bd01f12e62e3d8dd
的常规 CI 48472446673 20/20、PAKE CI 48472446652 4/4 全部成功。
实际 Linux GNU stable、Linux ARM64 GNU stable、macOS ARM64 stable
与独立候选 Linux/macOS 的故障恢复允许/拒绝测试均通过。
Rebase 合并 main e98f2025589b4b62db464f8964bd8171f7932b5b，
Git Tree f0a67dfbddfe2f625b38cdb9bcbcc541e52acbf9 完全一致。
继续独立普通安全审查切片，不宣称正式发布。
