# E13.2-C：真实目录邀请的来源符号链接拒绝

状态：本切片已验收（2026-12-13，最终证据见第 4 节）。以下保留候选时的行为与记录。基线 main 5dd59d4746244954f7e8f0be5d55b4c91d669bb4，
生产代码验收基线 c67b078c43b0541f42bcc851f2ff9e328b1cd519。
本切片只增加 Unix 回归测试，不修改生产代码、协议、权限、版本或 CI。
计划见 [06](plan/06-secure-invitation-extension.md)。

## 1. 验证边界

复用真实 ControlOwner、PAKE、双方连接和 Core worker。覆盖根目录链接、
目录内指向外部普通文件的链接、目录内指向外部目录的链接。
根链接返回 InvalidSource 且无 Core 事件。嵌套链接由 TM1 导入拒绝，
返回 Core；实际事件为同一 session 的 Started 和唯一 Failed
（Filesystem/Preparing/nonretryable），无后续传输阶段。
全部场景断言接收端不能进入批准回调、不能取得授权；
发送 share 计数及双方连接/KDF 计数归零；合法文件、外部哨兵文件及链接保持不变。

## 2. 本地证据及门禁

Linux Sprite Rust 1.99.1：
两项专项覆盖三场景，通过；最终独立工作区 core-transfer 全量
102 passed、0 failed、1 ignored（既有子进程辅助入口）。
严格 Clippy、根与适配器 Rustfmt、代码规模和 diff 检查通过。
首次构建限时退出，首次 Clippy 锁生命周期警告经显式 drop 修复并复验。

    cargo test --manifest-path adapters/invitation/Cargo.toml --locked --offline --features core-transfer --lib source_rejection -- --nocapture
    cargo test --manifest-path adapters/invitation/Cargo.toml --locked --offline --features core-transfer --all-targets
    cargo clippy --manifest-path adapters/invitation/Cargo.toml --locked --offline --features core-transfer --all-targets -- -D warnings

远端须完成常规 CI 20/20、PAKE 4/4、Linux/macOS 新测试实际日志核对、审查、Rebase 与独立 main 验收。
真实 symlink fixture 仅在 Unix 编译；不宣称 Windows 已完成对应场景。

## 3. 未解决边界

Core 的 validate_share_limits 跳过非普通文件；静态嵌套链接在
collect_manifest_sources 中被拒绝，但晚于 endpoint 和 store 初始化。
本测试证明拒绝批准及资源计数回收，不独立证明临时存储全部删除，
也不证明嵌套链接在资源初始化前被拒绝。
下一切片在已有有界 TM1 扫描中前移无效来源检查，保留导入复验，
明确结构化错误兼容性，再补齐恶意路径、无半导出和嵌套组合。
不提前关闭 E13.2-C，不进入 E13.2-D，不发布。

## 4. 最终验收

PR #65 准确候选 4e5fb28cbbe724594fbe1fb8a3b162d7203c2ea7
的[常规 CI 20/20](https://github.com/bruceblink/sendmer/actions/runs/49054258442)
和 [PAKE CI 4/4](https://github.com/bruceblink/sendmer/actions/runs/49054258444) 通过，
Rebase 合并为 d27d76fa6c0dc02c8357d5d7e54807b345ccbc5e。
候选与 main Tree 均为 e27a0b726047d0ea811e0b0fe167dbf26df5ba79。
独立 main [常规 CI 20/20](https://github.com/bruceblink/sendmer/actions/runs/49063370105)
及 [PAKE 4/4](https://github.com/bruceblink/sendmer/actions/runs/49063370104) 成功。
实际 [Linux GNU stable](https://github.com/bruceblink/sendmer/actions/runs/49063370105/job/150919937558)、
[macOS ARM64 stable](https://github.com/bruceblink/sendmer/actions/runs/49063370105/job/150919937736)、
[独立 Linux PAKE](https://github.com/bruceblink/sendmer/actions/runs/49063370104/job/150919937162)
与 [独立 macOS PAKE](https://github.com/bruceblink/sendmer/actions/runs/49063370104/job/150919936958)
均执行两个新增 source_rejection 测试且成功；
后两项各 102 passed、0 failed、1 ignored（既有辅助入口）。
保留第 3 节的资源初始化边界，后续 [58](58-e132-tm1-source-preflight.md) 处理前移检查。
E13.2-C 仍未退出，不进入 D、不发行。
