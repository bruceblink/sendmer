# E13.2-D：POSIX 实际 CandidateWorker 目录恢复测试候选

状态：PR #98 已 Rebase 合并，候选运行验收通过；独立 main 验收通过。

基线：main `0923593f84126e274926790e586ca36a92efd4c7`，tree `d8c714c3f19450371613cd888adf0cf4af24969e`。PR #97 已 Rebase 合并，候选常规 20/20、PAKE 4/4；独立 main 常规 8/8、PAKE 1/1，macOS ARM64 Stable 作业 153281911758 已通过，三平台原始日志已复核。见[上一切片](87-e132d-directory-recovery-fixture-stall.md)和[合并后验收记录](https://github.com/bruceblink/sendmer/pull/97#issuecomment-7764668760)。

## 目标及适用范围

- 父进程启动两个独立的真实测试子进程。发送端通过实际 CandidateWorker 创建目录 Ticket 和 Registry 会话。接收端只从原认证 Wire 接收该 Ticket。
- 仅在 POSIX 平台上暂停父进程拥有的测试发送端。接收端先确认真实数据进展，再等待实际 Core 可重试 Transferring Timeout 日志，父进程随后恢复发送端，使其完成清理与原 Worker 槽释放。固定限速仅用于给首次暂停留出数据预算，不作为超时证据。
- 原控制连接、原 Worker 和 Registry 所有权保持有效。首次 Core 实际结算后独立重开 FsStore，核实部分缓存、未完成状态和非全量缺失请求；通过一次性原签名许可调用第二次 Core。
- 在首次缓存检查完成后、授权发放前，以及第二次 Core 成功后、验证原始收据前，要求原 Worker 与 Registry 所有权仍有效、Share/Connection 租约仍占用，发送端没有终态事件。接收端在首次结算时检查单次可重试 Timeout、输出未提交、无关文件保留及缓存数量；第二次必须完成并与首次使用不同 Core 会话，所有接收事件归属这两个会话。
- 在原始 purpose-6 收据验证、Registry 成功结算和实际 Worker Complete/join 后，发送端仅产生一个 Completed 终态；最终复核输出、缓存和原 Share/Connection 资源归零。

## 证据边界

该候选暂停的是测试发送进程，而不是独立可调节的 provider throttle。它不会证明 Windows 上真实 CandidateWorker 恢复；也不会证明 CandidateWorker 收到的第二次 GET 与独立观察的缺失范围逐字节相等。原 root instrumented-provider 十项真实恢复用例仍对实际 GET 范围、次数、授权消费和第二次超时提供独立证据。不得删除或弱化这些回归。

## 验收门禁

1. 独立 main 常规 [CI](https://github.com/bruceblink/sendmer/actions/runs/49756917996) 8/8、[PAKE](https://github.com/bruceblink/sendmer/actions/runs/49756917847) 1/1，三平台原生关键日志已核验，满足提交远程候选前置门禁。
2. 本地 fmt、diff、代码规模自测及原 600/120 门禁。原草稿的 300 秒 Linux 运行预检在编译阶段以 124 退出，未获得运行证据；新草稿使用同一依赖缓存、禁用增量编译重试也在 300 秒编译阶段以 124 退出，仍无本地运行通过证据。
3. 全量候选常规 20/20、PAKE 4/4。Linux GNU 和 macOS ARM64 原生实际 POSIX 新测试需有真实成功日志；Windows 保持原 root 十项实际恢复、Worker 收据及 PAKE adapter 测试，不把 POSIX 跳过计作 Windows 新用例通过。
4. Rebase 后再次独立 main 8/8、PAKE 1/1。不得放宽门禁、改变生产接口、协议、发行设置或启用生产目录恢复；E13.2-D 继续保持当前阶段。

## 首轮候选失败与修复

原候选 `e70086a7dc463c587e4c8e5ec07a71a9be479b4f` 的[常规 CI](https://github.com/bruceblink/sendmer/actions/runs/49761117589) 为 17/20，[PAKE](https://github.com/bruceblink/sendmer/actions/runs/49761117472) 为 4/4。Linux GNU Nightly、Linux GNU Beta、macOS ARM64 Beta 三项在部分缓存检查成功后失败：发送端静默边界检查返回 Frame，接收端授权返回 Closed。原测试双方同时等待 cache-inspected，合法签名请求可能先于发送端静默边界检查到达。

新增 grant-ready 测试标记。发送端完成原 Worker、Registry、传输租约和无终态检查后才发出标记；接收端同时等待缓存检查和该标记，然后才发出原签名请求。原 Grant 验证、一次性许可、收据验证和所有既有断言保持不变。该标记不是协议授权。修复后的全量运行结果待验收。

## 第二轮候选失败与既有 Core 夹具修复

修复授权时序的候选 `977e85b676845f00f12dfe8e32a5fb706c4f286c`：[常规 CI](https://github.com/bruceblink/sendmer/actions/runs/49765440429) 17 成功、1 失败、2 取消，[PAKE](https://github.com/bruceblink/sendmer/actions/runs/49765440454) 4/4。Linux GNU Stable/Nightly 各三次、Beta 一次、macOS ARM64 Nightly 一次的实际 POSIX CandidateWorker 用例通过。Windows MSVC Beta 的既有 Core changed-cache、changed-ticket 用例返回实际下载成功而非预期 Timeout；macOS ARM64 Beta/Stable 作业取消，日志不可用。不能据此断言唯一根因。

既有 Core 测试夹具仅根据第四个 GET 选取停顿请求，且原先在 8 秒兜底结束后无条件放行数据。修复为确认实际根 hash 和完整 GET 范围、按实际发送数据进行停顿前 pacing、记录停顿字节和请求、等待真实 Core Timeout 及严格结算的证据后方可释放。测试外层原 45 秒期限保留；若夹具失效，测试失败而非超时兜底放行。原 1 MiB 停顿阈值、2 秒 Core idle timeout、四次/八次请求、缺失范围、缓存和拒绝断言不变；仅测试代码，未修改生产行为。仍需重新执行全量候选和独立主线验收。
## 候选验收与合并（2026-12-17）

PR [#98](https://github.com/bruceblink/sendmer/pull/98)，候选 `1c77d787cb427bfabb44310db11e35c8e6cd7fd0`，tree `ea20ff6c7f33418d200d3864a21c7f9052942c50`。Sprite 三项 Core 定向测试 3/3，再执行五轮重复 15/15；每轮真实停顿和精确缺失范围通过。候选[常规 CI](https://github.com/bruceblink/sendmer/actions/runs/49774260979) 20/20、[PAKE](https://github.com/bruceblink/sendmer/actions/runs/49774260951) 4/4（未通过作业定向重跑）。Linux GNU、macOS ARM64、Windows MSVC 原始日志核验，POSIX 新测试 Linux GNU Stable 三次、macOS ARM64 Stable 一次通过；Windows 不计 POSIX 通过。首轮 Windows Nightly 失败日志不可用，不能确定原因。

Rebase 后 main `d401b3d6a05bc76ecc7cc5ec74a8078f4d37e05c`，Git tree 与候选一致。[独立常规 CI](https://github.com/bruceblink/sendmer/actions/runs/49910867960) 8/8、[PAKE](https://github.com/bruceblink/sendmer/actions/runs/49910868166) 1/1，macOS ARM64 Stable 153823389371 及 Linux GNU、Windows MSVC 原生关键日志均已核验。见[合并前审计](https://github.com/bruceblink/sendmer/pull/98#issuecomment-7786561591)。下一切片 [89](89-e132d-candidate-worker-invalid-recovery-receipt.md) 满足建立远程候选的前置条件。见[独立主线最终验收](https://github.com/bruceblink/sendmer/pull/98#issuecomment-7789352742)。
