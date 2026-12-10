# E13.1-A10 v0.14.0 Windows 原生控制台交互验收

状态：新增 Windows 原生交互候选，待最新准确 head 的实际 Windows CI。
基线 PR #47 准确验收 head 723234a5acb632ea34449c792de7e9b15dd46d1b，
常规 CI 48491715940 20/20、PAKE CI 48491715854 4/4。
Linux GNU nightly job 148963969236、Windows MSVC nightly job
148963969344 实际通过原 Worker 的四种 slot wait 场景：
真实连接释放、定向撤销、TCP 断开与原邀请到期。
Rebase 合并 main f35cefb57d2c02ddc3983eb5ae518fd26ea9bcd6，
Git Tree 9b894a27372225f2ce5b5fa1f44976397292f190 完全一致。
这些证据不替代 Windows 原生 CLI 控制台交互。

## 1. 原生测试环境

原 Windows 进程测试只检查重定向 stdin/stdout/stderr 的拒绝及参数，
不构成真实终端证据。新增标准库 ctypes 的 Windows ConPTY fixture，
调用系统 CreatePseudoConsole 与 CreateProcessW STARTUPINFOEX。
每个真实 CLI 角色使用自己的原生伪控制台，不使用 MSYS/Git Bash 的
POSIX PTY、模拟按键结果或生产测试开关。
实际 binary 由独立且附着于同一 console 的 Python observer 启动；
observer 在调用前后使用 GetConsoleMode 分别比较 stdin、stdout、
stderr 的真实模式。只在三个模式完全恢复后输出固定 restoration
marker 并返回原真实 binary 退出码。模式不一致返回 125，不能通过。
实际 CLI 的原 crossterm raw mode、隐藏输入、PAKE、原批准、
Core 和回执路径均不改变。

输入经实际 ConPTY input pipe 的 UTF-8 字节流，输出由独立 reader
持续读取，捕获上限 32 KiB；仅在内存移除 VT presentation 序列，
保留应用文本供断言，绝不输出完整 transcript、短口令、Ticket 或 pin。
每个 observer 使用专用 kill-on-close Windows Job Object；
初始进程以 suspended 创建，在归入 Job 后恢复，避免失败时留下
实际 CLI 子进程。关闭先结束 fixture Job，再关闭输入与 ConPTY，
保持输出 reader 运行以避免关闭期间的管道阻塞。
所有 console/pipe/job/attribute list/process/thread handle
由 fixture 拥有。CI 步骤具有 8 分钟外层边界。
不将测试 fixture 当作生产 Windows console wrapper 或安全沙箱。

## 2. Windows 与既有 POSIX 场景

原 cli_pty.py 保留 POSIX transport；Windows 根据 os.name 选择
native ConPTY transport 并复用相同真实应用级场景。
Windows 两套 stable toolchain（MSVC/GNU）运行当前根 sendmer.exe invite；
独立候选 PAKE Windows stable job 运行真实 candidate.exe。
CI 不以缺少 ConPTY 为由 skip，实际系统 API 失败就是门禁失败。

覆盖：
- 普通/空文件真实双边批准、原文件输出与双向完成；
- 双方或单方 opt-in recovery 的首次正常交付，成功缓存条目清理；
- sender/receiver 拒绝、stale ALLOW typeahead 不得授权、错误 pin/口令；
- 原短口令隐藏输入不回显，实际 raw-mode 与 console 模式恢复；
- 非法 cache root 与同名、嵌套、大小写别名路径在认证前拒绝，
  不创建输出，保留原缓存 sentinel；
- 控制台 Ctrl+C、原邀请过期、隐藏输入中断。
原 Windows noninteractive 进程负向回归仍保留。

Windows 本切片不要求创建 symlink（权限未统一），使用 Windows
大小写变体作为独立路径用例。Unix 的独立 TCP、SIGSTOP/SIGCONT
故障、Linux 隔离 QUIC netem 场景保持原门禁，不在 Windows 模拟替代。
Windows 实际数据断网签名恢复和跨设备弱网不属于本次新增证据；
不把首次正常 opt-in 文件交付称作断网恢复。

## 3. 本轮实际本地检查及验收边界

Sprite Linux x86_64 实际 Python AST、POSIX dispatch、VT presentation
合成字节规范化检查通过；原真实 TCP 夹具与实际隔离 UDP/TCP netem
自检通过。复用保留的历史 A6 正式根二进制，经调整后的 POSIX
native PTY 实际完成 PAKE、双方批准、文件一致、双方退出 0
及 terminal 恢复。该历史兼容性验证不是最新 head 或 Windows 证据。
根/独立候选/原型 Rustfmt、183 文件规模门禁（600/120）、
5 项规模门禁自测、4 个协议样本/指纹向量、Git diff --check 通过。
本地不存在 Windows 内核或 Wine；未运行任何新 Win32 API。
之前的 Sprite Cargo 共享依赖 I/O 限制仍存在，本轮没有重建最新 binary。
真实 Windows native console、现有 POSIX 与 QUIC 全量回归、
actionlint 以及完整两套 CI 需要准确 head 远端验收；
不能以 AST、模拟或历史二进制结果代替。

    python -B adapters/invitation/tests/cli_pty.py target/debug/sendmer.exe invite
    python -B adapters/invitation/tests/cli_pty.py <candidate.exe>

本轮只改测试、CI 与开发文档，不改生产源码、密码参数、协议、
依赖、锁文件或版本。下一步完成 Windows 原生交互验收与合并，
汇总剩余生产安全审查证据、确认发行边界，再进入五目标无上传发行
演练及统一 0.14.0 版本收敛。不提前冻结、创建 Tag 或 Release。

## 4. 首轮 Windows 失败及原生标准句柄修复（2026-12-10）

PR #48 首个准确 head 13e9648df34f67a59dce52035ee7fbf0596c4a1a
的 PAKE Windows stable job 148970156793 在新 native console 步骤失败。
实际日志显示 Python observer 的 GetConsoleMode 返回 Win32 error 6，
发生在真实 candidate CLI 启动之前；不能据此判定生产输入或授权逻辑失败。
修复 observer 在已附着的原 ConPTY 内显式打开 CONIN$ 与 CONOUT$，
取得三个可继承的真实控制台句柄并设置标准句柄；
通过 CreateProcessW / STARTF_USESTDHANDLES 把它们交给原 CLI。
保留同一原 console、原 kill-on-close Job、原退出码和三个 console mode
逐项完全一致的恢复断言。固定状态 marker 经真实 WriteConsoleW 输出；
不把管道当作控制台，不重新创建 console，不修改初始模式或生产 raw mode。
退出时恢复 observer 自己的标准句柄并关闭 fixture-owned handles。
参考 Microsoft Learn GetStdHandle、Console Handles 与 CreateFile：
https://learn.microsoft.com/en-us/windows/console/getstdhandle
https://learn.microsoft.com/en-us/windows/console/console-handles
本地 Python AST、183 文件规模门禁和 Git diff 检查通过；
本地无 Windows 内核，新的实际句柄绑定和所有原交互仍待准确 head CI。
不扩大生产范围、不增加依赖、不修改版本。

## 5. 真实 Windows 句柄修复证据与历史输入验收分离

准确 head 7d849bf441ebd8b8038c833ec06d018fd8414a4a 的
Windows candidate job 148973348333、根 Windows MSVC stable job
148973500029 与 GNU stable job 148973500078 均实际输出 PASS success
和 PASS empty，证明显式控制台句柄修复使真实交付及模式恢复通过。
三作业随后同样在原 sender-deny 组合用例中，发送端尚未显示确认
提示即返回 3。此用例原本同时注入 stale ALLOW 与新的人工拒绝；
Windows 原生控制台可能在清理历史输入时直接 fail closed。
实际提前拒绝本身不能证明历史 ALLOW 已授权，但原组合用例没有
区分正常提示后拒绝与提示前安全拒绝。
现分成 sender-deny（必须显示正常确认提示、发送新的空 Enter）
及 sender-stale（仅在认证前输入旧 ALLOW；若出现真实确认提示，
只发送新的拒绝；允许安全的提示前拒绝）。
历史输入专项必须返回实际本地拒绝文本与退出码 3，
接收端不得到达其确认提示，双方不得成功，禁止回执、输出及缓存，
仍必须验证实际控制台模式恢复。默认和双方 recovery opt-in 各
执行一次两类用例。正常拒绝、错误指纹/口令等原场景不放宽。
新增 portable fixture 状态机 3/3（提示后拒绝、提示前拒绝、
错误推进接收端授权必须失败）通过；仅测试 fixture，不修改生产逻辑。
最新全量真实交互与 CI 待复验。


## 6. 最终 A10 验收与合并（2026-12-10）

PR #48 准确 head f62436dc4994a4e1582e4025808b7cb64f825753
常规 CI 48495365972 20/20、PAKE CI 48495365900 4/4 通过。
根 Windows MSVC stable 148976317530、GNU stable 148976317535
实际原生控制台步骤通过；独立 candidate 148976197607 实际 17 项
场景全部通过，包括 stale 拒绝、明确拒绝、恢复 opt-in、路径保护、
Ctrl+C、过期和三项 native console mode 恢复。
Rebase 合并 main 0d33c6c1d99526fbaa303b6e13d70d44e383ea4f，
Git Tree 1e4563697bfa3550c4f692cb73e4bcd6865a6ce2 完全一致。
本阶段已验收，不将 Windows 正常 recovery opt-in 交付解释为
实际独立数据断网恢复。继续最终安全审查与发行演练。
