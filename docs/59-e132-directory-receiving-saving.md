# E13.2-C：多层目录接收与已有目标保护

状态：候选（2026-12-13）。基线 main e4b05066c3bccca130409ef5a9d2af0dd6aa12c3，
Git Tree d9f7c6fcc2452461f19fb0210ec012c5e082caa2。
已验收代码基线为 306bdf9854dd0dee72ed12e6c7ee97153cbcdf33。
[阶段计划](plan/06-secure-invitation-extension.md)，[前置验收](58-e132-tm1-source-preflight.md)。

## 1. 本次范围

只增强真实独立接收进程的目录邀请测试，复用原 PAKE、批准、加密 Ticket、Core TM1、
签名回执和资源结算。不新增生产代码、依赖、协议、默认选项或 CI 作业。
不改变既有目录邀请接收方 8 条目、4 文件、1024 payload 字节和 8 MiB 清单的 fixture 配额。

- 正向目录：四个目录、四个文件，恰好 8 个条目，4 个文件、10 payload 字节；
  包含多层目录、两处空目录、零字节文件，以及不同目录下内容不同的同名文件。
  双方确认的摘要精确计数；父进程及实际接收子进程核对目录每一层的完整名称、
  四个文件的实际字节、每项可移植权限和修改时间，成功缓存条目清理，唯一成功终态，
  签名回执以及双方 share/connection/KDF 计数归零。
- 保留完全空目录正向场景，加强输出根及缓存条目检查。
- 目录冲突：已有目标包含哨兵与嵌套同名文件，验证不覆盖、不合并，
  原目标完整内容和目录结构不变，输出父目录没有额外 staging 或目标条目。
- 文件冲突：拟保存目录的位置已有普通文件，验证原内容不变，无其他输出。
  两种冲突均要求接收端唯一失败终态为 target_conflict/exporting/nonretryable、
  适配器 Core 错误、发送端不能报告成功且完成资源结算。

## 2. 本地验收证据

Linux Sprite Rust 1.99.1，锁定依赖、离线运行：

    cargo test --manifest-path adapters/invitation/Cargo.toml --locked --offline --features core-transfer --lib control::prepare::delivery::tests::directory:: -- --nocapture
    cargo test --manifest-path adapters/invitation/Cargo.toml --locked --offline --features core-transfer --all-targets
    cargo clippy --manifest-path adapters/invitation/Cargo.toml --locked --offline --features core-transfer --all-targets -- -D warnings

四项专项均通过；完整独立适配器 103 passed、0 failed、1 ignored（既有子进程辅助入口）。
严格 Clippy、根及适配器 Rustfmt、211 个代码文件规模检查与 diff 检查通过。
首次两次编译限时退出，随后准确源码完成编译及上述实际测试。

## 3. 剩余边界与候选门禁

此切片验证冲突失败后的目标内容和输出父目录，不等同于保存过程中人为注入磁盘错误、
断电或取消的完整测试。失败后已验证缓存可保留，不要求删除合法恢复数据。
Unix 测试验证支持的 POSIX mode；Windows 路径使用原可移植 readonly 检查，
本地不宣称实际运行 Windows/macOS 或测试所有 ACL、owner、安全描述符及只读属性组合。
保留恶意路径、清单、保存中途失败清理及跨平台组合待验收。

要求候选常规 CI 20/20、PAKE 4/4，实际 Linux/macOS/Windows 新目录测试日志，
审查、Rebase、准确 main Git Tree 和独立 main 复验全部通过。
E13.2-C 目录接收与保存功能完善不提前退出；无新 Tag 或 Release。
