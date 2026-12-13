# E13.2-C：多层目录接收与已有目标保护

状态：已验收（2026-12-13，第 5 节）。原候选基线 main e4b05066c3bccca130409ef5a9d2af0dd6aa12c3，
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

## 4. Windows 原生交互测试故障及确定性修复

初始候选 51d61b4e90b2b453603473b9ef10f39f7effb6d0，
Tree 0cfbd268ec2a257c8ae571997efec51632966478：
[常规 CI](https://github.com/bruceblink/sendmer/actions/runs/49085716374)
首次 19/20，[PAKE CI](https://github.com/bruceblink/sendmer/actions/runs/49085716404) 4/4。
实际 Linux GNU、macOS ARM64、Windows MSVC/GNU 的四项目录测试均通过。
[Windows GNU stable 首次作业](https://github.com/bruceblink/sendmer/actions/runs/49085716374/job/150990562243)
失败于原单文件 receiver-deny 场景（双方 opt-in 签名恢复），等待发送方确认提示。
脱敏诊断显示接收方已观察到口令提示，退出码为 3，发送方仍在等待。
该退出码覆盖终端不可用与本地拒绝，不能仅凭日志证明具体拒绝原因。
同一提交只重跑失败作业一次；[复验作业](https://github.com/bruceblink/sendmer/actions/runs/49085716374/job/151002315266)
实际通过原失败场景和原生控制台门禁，常规 CI 20/20。保留首次失败，不把复验写成根因修复。

源码核查发现确定性缺陷：Windows fixture 使用五个空格或连字符分隔符提取六词口令，
但生产生成器以空格分隔六个完整词，冻结 EFF large v1 的 7776 词包含 4 个内含连字符的词。
在真实字典的四个连字符词各六种位置的合成输入上，旧提取规则 24/24 截断。
该缺陷能够导致不完整输入被本地口令解析拒绝，与当前故障相符；
由于历史日志不保存口令，不宣称已证明首次故障由该缺陷唯一导致。

修复仅在测试工具：publication_fields.py 按六个空格分隔的完整词提取口令，
词内允许单个连字符；以实际已观察到的下一条等待提示作为完整边界。
保持 Windows ConPTY 的无换行、CR/LF 与空格填充兼容，以及 POSIX 换行合同。
cli_pty.py 使用同一提取函数，在每次原生交互 smoke 前执行确定性自测；
仍执行所有真实交互场景和原有断言，不允许缺词、多词或额外后缀，
不打印实际口令或原始终端文本。

Linux Sprite 本地：
- 旧 Windows 解析器在 24 个确定性合成样例中全部截断。
- 新解析器 130 个正向、35 个负向样例全部通过；原脱敏自测和 Python 语法检查通过。
- 使用锁定依赖重新编译实际独立 CLI（前两次构建限时退出，后续构建成功）。
  Linux POSIX PTY 实际完成 14 个基本/签名恢复授权场景及 1 个无效恢复缓存场景。
  根/独立适配器 Rustfmt、212 个代码文件规模、diff 检查通过。
- 本地未运行 Windows ConPTY 或需要额外网络隔离权限的全部网络故障场景；
  修订候选仍需完整普通 CI 20/20、PAKE 4/4、Windows 原生控制台及解析器自测日志、
  Linux/macOS/Windows 四项目录测试、审查、Rebase 和独立 main 复验。

不修改生产字典、口令解析、安全确认、终端模式、等待期限、协议、依赖、
版本或 CI 门禁。E13.2-C 保持未完成，不提前发布。

## 5. 最终验收

修订候选 f8821100cc914fcf95058fa0bb5e9d1b4277f824，
Tree 43aa9fe4ee730bdbdb55d5cd6097db6e60eaaeef；
[常规 CI 20/20](https://github.com/bruceblink/sendmer/actions/runs/49090746843)、
[PAKE 4/4](https://github.com/bruceblink/sendmer/actions/runs/49090746882) 首次运行通过。
[PR #68](https://github.com/bruceblink/sendmer/pull/68) Rebase 合并为
45986034314bbb0ecf9cbc9f60f89702ed11ee25，Tree 与修订候选一致。
独立 main [常规 CI 20/20](https://github.com/bruceblink/sendmer/actions/runs/49092382419)、
[PAKE 4/4](https://github.com/bruceblink/sendmer/actions/runs/49092382370) 均首次通过。

- 实际 [Linux GNU](https://github.com/bruceblink/sendmer/actions/runs/49092382419/job/151011614807)、
  [macOS ARM64](https://github.com/bruceblink/sendmer/actions/runs/49092382419/job/151011614691)、
  [Windows GNU](https://github.com/bruceblink/sendmer/actions/runs/49092382419/job/151011614779)、
  [Windows MSVC](https://github.com/bruceblink/sendmer/actions/runs/49092382419/job/151011614716)
  stable 日志确认四项目录测试、130/35 口令解析自测、脱敏及原 receiver-deny 场景通过。
- 独立 Linux/macOS 适配器各 103 passed、0 failed、1 ignored；Windows 101 passed、
  0 failed、1 ignored，Unix 专属来源测试不适用。
- 保留第 4 节历史首败和确定性解析缺陷的区别；未证明历史失败的唯一根因。
- 目录接收及已有目标保护切片已验收，E13.2-C 不退出；继续 [60](60-e132-invalid-directory-manifest.md)。
