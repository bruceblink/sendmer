# E13.2-C：目录保存中途失败与缓存重新保存

状态：已验收（2026-12-13，第 5 节）。原候选基线 main ddf1ba62a23b625724fd39f5fe0e58f893b091e3，
Git Tree 5a4baa95ec1e897fa38cf340116fb8e0da03333f。
[阶段计划](plan/06-secure-invitation-extension.md)，[前置验收](60-e132-invalid-directory-manifest.md)。

## 1. 范围与故障方式

复用真实本地 iroh Provider、合法 TM1、目录检查接收入口和真实持久缓存。
构造两个普通文件与一个嵌套目录，绑定实际根 hash、条目/文件数量、字节数及清单摘要。
只在测试构建且启用持久恢复功能时，给实际 TM1 文件导出增加任务局部的一次性回调。
回调在导出流完成且文件长度通过检查后执行；检查首个文件实际字节、临时目录归属及最终目录不存在，
再在后续目录应创建的位置写入普通文件。真实文件系统操作因此失败，不注入虚假的返回错误。
该回调不影响无关并行测试、不进入生产构建，也不会影响下一次无回调的正常接收。

## 2. 验收合同

- 首次接收必须真实下载并开始保存，首文件的完整字节已实际写入临时目录。
- 后续目录创建操作产生真实 I/O 错误；唯一失败终态为 filesystem/exporting/nonretryable，
  同一会话，不能报告成功。
- 最终目录不存在，保存目标父目录只保留原有无关文件，临时目录和测试阻塞文件均已清除。
- 完整持久缓存条目保留，关闭原 Provider 后以同一已批准摘要和同一缓存重新接收；
  两个文件的实际内容、嵌套目录结构及无关文件一致，唯一成功终态，缓存条目清除。
  这证明已验证完整缓存可以重新打开并保存，不是 E13.2-D 的范围恢复或新授权功能。

## 3. 本地验收记录

Linux Sprite，Rust 锁定依赖、离线执行：

    cargo test --locked --offline --no-default-features --features manifest,persistent-recovery --lib checked_directory_mid_save_failure -- --nocapture
    cargo test --locked --offline --no-default-features --features manifest,persistent-recovery --lib
    cargo clippy --locked --offline --no-default-features --features manifest,persistent-recovery --lib --tests -- -D warnings
    cargo clippy --locked --offline --no-default-features --features manifest --lib --tests -- -D warnings

真实中途保存故障专项通过，完整 Core 249 passed、0 failed、2 ignored（既有忽略项）。
首次严格 Clippy 发现测试辅助代码的临时标签集合未被读取，已改为通过标签构造实际集合映射，
保留标签所有权直至 Provider 构建结束。修订代码重新执行完整 Core 测试和严格 Clippy 通过；
仅 manifest feature 的严格 Clippy、Rustfmt、214 个代码文件规模和 diff 检查通过。
一次修订后编译外层限时退出，随后准确代码重试通过。

## 4. 验收门禁和边界

候选常规 CI 20/20、PAKE 4/4，核对 Linux、macOS 和 Windows 实际新测试日志；
审查、Rebase、准确 main Tree 与独立 main 复验通过后才关闭本切片。
本测试只证明可控的目录创建故障及有序关闭后的清理、完整缓存重新保存；
不证明磁盘耗尽、断电、关闭超时、所有 ACL/路径别名或恶意并发替换情形。
保留现有关闭超时后后台任务所有权不确定时的保守策略，不删有效恢复数据。
不修改生产协议、授权、缓存策略、默认参数、版本、CI 门禁或超时。
E13.2-C 已按第 5 节和 [62](62-e132c-exit-e132d-plan.md) 完成研发验收；后续按已审查计划进入 E13.2-D，仍不自动发行。

## 5. 最终验收

候选 837816cb10078af22ee83c46035543a82a37073a，
Tree e387893bbf3a1ee17e2a838d595b8648db95abf0；
[常规 CI 20/20](https://github.com/bruceblink/sendmer/actions/runs/49098866090)、
[PAKE 4/4](https://github.com/bruceblink/sendmer/actions/runs/49098866094) 首次通过。
[PR #70](https://github.com/bruceblink/sendmer/pull/70) Rebase 合并为
a9846f79f358274e67d0bd1eb7cacfdcfe76b648，Tree 与候选一致。
独立 main [常规 CI 20/20](https://github.com/bruceblink/sendmer/actions/runs/49100456638)、
[PAKE 4/4](https://github.com/bruceblink/sendmer/actions/runs/49100456637) 均首次通过。

实际 [Linux GNU](https://github.com/bruceblink/sendmer/actions/runs/49100456638/job/151037123834)、
[macOS ARM64](https://github.com/bruceblink/sendmer/actions/runs/49100456638/job/151037123935)、
[Windows GNU](https://github.com/bruceblink/sendmer/actions/runs/49100456638/job/151037123785)、
[Windows MSVC](https://github.com/bruceblink/sendmer/actions/runs/49100456638/job/151037123831)
stable 日志均确认 checked_directory_mid_save_failure_cleans_staging_and_reuses_cache 实际执行成功。
完整缓存重新保存和中途目录创建故障验收完成。保留第 4 节限制，未证明磁盘耗尽、断电及所有并发替换。
阶段退出及后续开发顺序见 [62](62-e132c-exit-e132d-plan.md)。
