# v0.14.0 发布前置稳定性核查

状态：候选，等待完整远端验收。仓库所有者手动启动正式发布，自动研发不创建 Tag、Release 或上传 crate。

## 基线证据

- PR #50 已合并，候选 f1b3c66249660c964b1d3f3b232118756cfb28ae 与 main d84cae5a6eba14de8a7549026f3e50bfef39f4ff 的 Git Tree 均为 002a8bf15e94537f87765b7c9008321b600c56b7。
- [常规 CI 20/20](https://github.com/bruceblink/sendmer/actions/runs/48503705815)、[PAKE 4/4](https://github.com/bruceblink/sendmer/actions/runs/48503705825)、[五目标发行演练 8/8](https://github.com/bruceblink/sendmer/actions/runs/48503705878)。
- [main 普通 CI](https://github.com/bruceblink/sendmer/actions/runs/48506274275) 首次 19/20；Linux GNU nightly 的 resume_receiver_worker 返回值断言不满足，父进程未到达 second-stalled。相同 SHA [复跑](https://github.com/bruceblink/sendmer/actions/runs/48506274275/job/149033909463) 通过；首次失败原因仍不明。
- [main PAKE](https://github.com/bruceblink/sendmer/actions/runs/48506274177) 4/4。

## 本轮范围

仅调整测试和前置工作流，不修改生产 Rust、协议、配额、版本、依赖或锁文件。

保留原真实 provider 第一次/第二次 1 MiB throttle 屏障、完整 missing GET 比较、撤销前无终态、撤销后无输出、缓存保留及 Registry Revoked 断言。测试诊断只输出合成场景、开始/终态计数、固定 ControlError、TransferErrorCode、phase、retryable、请求序号及许可字节数，不输出 Ticket、pin、短口令、路径、原始错误链或签名。父进程等待本地标记时观察实际子进程退出，避免将已失败子进程掩盖为屏障超时。不改变原 35 秒父进程等待、8 秒 provider 等待及 2 秒接收 idle timeout。

Linux GNU stable 与 pinned nightly 在原完整测试之后分别额外执行 5 次目标测试和 2 次默认并行完整 CLI 单元测试，任何一次失败即失败，不重试掩盖。增加 PAKE 触发路径，release/ 候选涉及源代码或脚本的 PR 必须重新执行五目标无上传演练。本切片用于获得重复验收和诊断证据，不声称已修复首次失败根因。

独立 release-preflight.yml 只在可信 main push（相关路径）或 main 手动 dispatch 中使用现有配置，权限 contents: read，无 PR 触发、无发布、无上传。以 GET 查询仓库 immutable releases 并要求 enabled=true；仅检查 CARGO_REGISTRY_TOKEN 是否非空，不输出任何凭证，不声称验证实际 registry 发布权限。原 release.yml 不改，正式发布门禁不放宽。现有 Tag push 会触发正式 workflow，避免同时手工建立与工作流竞争的 Release。

## 验收

本地 Rustfmt、代码规模及自测、协议样本、发行契约和配置脚本的正负向 mock 检查作为静态/合成证据。原生完整 Cargo 编译因 Sprite 共享依赖读取阻塞，不能用旧二进制代替当前候选。准确候选须通过常规 CI（含两组重复门禁）、PAKE CI、五目标无上传演练和代码审查；合并后核对 Git Tree、主线 CI 及可信 main 配置 preflight。实际结果尚待回读。
