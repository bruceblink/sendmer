# E13.2-D：Windows 原生 CandidateWorker 目录恢复验证

状态：PR #101 候选与合并后主线验收均已通过。当前切片收紧 Windows 调试断点识别，待重新走候选门禁。

合并后 main `7f98185e7c7eb4194266139c3ff7929d16be0ae4`、tree `325d48df791734fc79dd1da31eb2bee45bbc28aa`。PR [#101](https://github.com/bruceblink/sendmer/pull/101) 的候选常规 CI 20/20、PAKE 4/4，合并后独立 main 常规 CI 8/8、PAKE 1/1，原始日志已复核，见[候选审计](https://github.com/bruceblink/sendmer/pull/101#issuecomment-7814818523)。

## 测试设计

- 保留 POSIX 两个实际 CandidateWorker 独立进程用例，不改变现有断言。Windows MSVC/GNU 共用实际 sender、receiver、原控制连接及一次性签名 grant 和正负收据场景，使用同一独立缓存和 BAO 导出范围观测。
- Windows 专用测试夹具通过系统自带 PowerShell 启动测试辅助调试器。辅助脚本使用公开 Win32 调试接口，并在附加后等待真实 attach breakpoint：待处理调试事件期间系统暂停被调试进程的全部线程。仅附加测试自身的 live sender Child。脚本只把首次 `EXCEPTION_BREAKPOINT` 作为暂停边界，并把其它异常交还系统。专用线程处理 attach 事件、关闭事件提供的文件句柄，不读取或修改目标内存；非 attach breakpoint 异常交还系统。
- 仅在收到真实暂停信号后释放接收进度阻塞。观察现有 Core 的真实可重试 Transferring Timeout 记录后，继续调试事件并 detach，而非伪造超时或关闭原控制连接。释放通道与 Drop 保障在断言失败时退出暂停；辅助线程有限等待，调试器异常退出按系统 kill-on-exit 清理测试子进程。
- Windows 同时设置 TMP/TEMP，使实际 sender 临时目录归属本用例；最终要求两次 Core 结算，原 grant 一次，收据正负两种结果，目录内容、未改动文件、缓存和发送临时目录清理全部正确。
- Win32 API 依据：[DebugActiveProcess](https://learn.microsoft.com/en-us/windows/win32/api/debugapi/nf-debugapi-debugactiveprocess)、[Debugging Events](https://learn.microsoft.com/en-us/windows/win32/debug/debugging-events)、[Writing the Debugger's Main Loop](https://learn.microsoft.com/en-us/windows/win32/debug/writing-the-debugger-s-main-loop)。没有使用未公开 NtSuspendProcess。

## 验收边界与门禁

Sprite root/adapter fmt、Git diff、代码规模检查器 5/5、250 文件 600/120、离线 locked metadata 均通过。Linux Sprite 的独立小型 harness 使用锁定 windows-sys 0.61.2 对实际 Windows helper 源码完成 cargo check；该结果仅证明 Rust 与 Win32 API 声明的类型一致，未链接或运行 Windows 程序。PR #101 的 Windows MSVC/GNU 候选作业已实际运行新增测试。Sprite 只安装 Linux target，尚未取得 Windows 原生测试结果。

完整候选必须保持常规 CI 20/20、PAKE 4/4；Windows MSVC/GNU 两项新增实际用例、范围单测、原十项 root 及三项 Worker 收据通过，macOS/Linux 原两项 POSIX 用例及范围单测通过，原生 release smoke 通过。必须核对日志并 Rebase 后独立 main 8/8、PAKE 1/1。未证明实际 CandidateWorker 的完整序列化 Wire GET 帧。没有生产逻辑、协议、依赖版本、门禁或发行改动，不进入 E13.2-E。
