# 邀请 CLI、安全边界与发行演练历史

> 历史快照，仅供追溯，不是当前执行指令。
> 来源：main 4e945767595e5347fd8662012b8b8abaefeff946 的 docs/MAINLINE.md 第 1171–1388 行。
> [当前主线索引](../../MAINLINE.md) · [历史索引](../90-history-index.md)

---


**E13.1-A8 v0.14.0 正式 CLI 显式签名恢复选项（候选，2026-12-10）**：
A7.6 准确 head e260c0dd3f14f531bbbb2e475a4a9924a0628178 的
普通 CI 20/20、PAKE CI 4/4、实际生产 Worker 恢复和定向撤销均通过。
根正式 CLI 与独立候选共用新增 sender --allow-resume 和 receiver --resume；
接收恢复必须显式绝对 output/cache 路径及 --download-idle-timeout-ms 1000..60000，
拒绝重复、未知、缺项、角色混用。默认关闭且原默认行为不变。
恢复模式每 checked Core 仅一次 data attempt，仍依赖原严格 evidence、
一次签名 Grant、双方真实 ALLOW、原 Ticket/控制连接/截止时间和实际结算。
双方显示实际本地策略，接收端提示部分数据可能留存；缓存根先只读校验，
实际缓存由授权后的 Core 创建。无新增协议字段、依赖、锁文件或发布版本变化。
共享参数解析实际 Rust 1.91/1.99.1 各 4/4、独立严格 Clippy、
174 文件静态门禁及 PTY 脚本语法通过；新增根/候选进程及双终端回归
尚待最新完整 CI，本地整包 Cargo I/O 阻塞。
详见 [37-invitation-cli-recovery.md](../../37-invitation-cli-recovery.md)。
仍须补齐正式 CLI 故障恢复/拒绝许可专项证据、Windows 原生控制台、
生产参数安全审查及发行验收；不提前冻结或发布。

**E13.1-A8.1 v0.14.0 正式 CLI 故障恢复与许可拒绝（候选，2026-12-10）**：
A8 的 PR #41 已完整通过普通 CI 48470159052 20/20、PAKE CI 48470159231 4/4；
准确验收 head 1bd7f3c485230ad00f1e596aae3794c63399e72c 经 Rebase 合并至 main
c408da88a69d78386fd2f52b08a3ba557ddc24b1，Git Tree 完全一致。
本切片从该 main 开始；新增邀请 sender --max-upload-rate 复用既有 Core
payload 限速，默认关闭。恢复 receiver 新增固定脱敏 Core 尝试状态；
未允许恢复的 sender 仍在原请求头边界拒绝、未读正文或验证签名，
使用 ResumeDisabled 区分本地策略并保持退出码 4。
新增根正式入口与独立候选共享的真实 POSIX 双终端 fault smoke，
在实际部分缓存 checkpoint 后暂停/恢复原限速 sender；
要求真实 idle timeout，双方允许时两次 Core、实际输出/回执/缓存清理，
发送方拒绝时一次 Core、明确拒绝、无输出、保留失败缓存及发送临时目录清理。
快照仅用于故障调度/摘要核对，不作为恢复授权或精确 missing GET 证据。
Rust 1.91/1.99.1 独立参数测试各 5/5、独立 Clippy、175 文件/格式/
协议向量及 PTY 语法通过；整包本地 Cargo I/O 超时退出 124，
两个新增真实故障场景与完整 Clippy 待最新 CI。
详见 [38-invitation-cli-fault-recovery.md](../../38-invitation-cli-fault-recovery.md)。
完成后继续生产协议及安全审查、Windows 原生控制台与跨平台发行验收；
不提前冻结、更新版本或发布。

**E13.1-A9.1 v0.14.0 生产邀请安全边界审查与恢复目录隔离（候选，2026-12-10）**：
A8.1 的 PR #42 准确 head 939b4bc6dbc54da5c3faf5a0bd01f12e62e3d8dd
普通 CI 20/20、PAKE CI 4/4 成功；Linux x86_64/ARM64、macOS ARM64
真实 CLI 故障恢复及许可拒绝通过，经 Rebase 合并至 main
e98f2025589b4b62db464f8964bd8171f7932b5b，Git Tree 一致。
普通安全设计审查核对六词、PAKE/KSF、密钥/签名、固定帧、TTL、
资源与原 Grant/Receipt/实际恢复资格边界；未宣称独立密码学认证。
审查发现绝对 output/cache 仍可重叠，成功 cache 清理可能删除其中的输出；
新增统一只读路径隔离 preflight、已有祖先 canonical/缺失 suffix、
路径证据消费复核、实际 checked TM1 导出前按原 lease cache root 复核。
拒绝相同/嵌套/已有别名重叠及 ParentDir；Windows/macOS 保守折叠大小写。
原直接 Ticket 行为不变；不防御恶意本地进程并发路径替换。
独立路径测试 Rust 1.91/1.99.1 各 3/3、参数各 5/5、路径 Clippy、
176 文件/格式/协议向量及 PTY 语法通过；新增 Core/终端测试待最新 CI，
本地整包 Cargo I/O 超时 124。详见
[39-invitation-security-boundaries.md](../../39-invitation-security-boundaries.md)。
资源压力、剩余安全审查、Windows 原生控制台及发行演练仍开放；
不提前冻结协议、更新版本或发布。

**E13.1-A9.2 v0.14.0 真实邀请资源压力与服务槽位复用（候选，2026-12-10）**：
A9.1 的 PR #43 准确 head ccecec2bad984473370b60cc240c257ece9ec38c
普通 CI 20/20、PAKE CI 4/4，Linux/macOS 目录别名及终端、
Windows MSVC 目录隔离和大小写测试通过，经 Rebase 合并至 main
d8a51eb8928c2f739081045fa3b651610ce7d999，Git Tree 一致。
新增四项真实回环 TCP/PAKE/Core 资源压力回归：4 connection/2 KSF
联合饱和与额外拒绝、接收 KSF 耗尽在 Hello 前关闭、单邀请五次真实
失败后的第六次准入限流且其他邀请正常、真实 share 饱和拒绝第二
文件准备且无 Core 事件，原 Worker 实际 join 后可复用。
严格核对拒绝后的真实资源计数、恢复认证、撤销/owner close 后 join
及实际 Core 终态。只改测试与文档，不改生产限额、密码参数、协议或依赖。
Sprite Rust 1.91/1.99.1 生命周期各 32/32、177 文件/格式/向量通过；
新增真实压力测试待最新 CI，本地 Cargo I/O 超时 124。
详见 [40-invitation-resource-pressure.md](../../40-invitation-resource-pressure.md)。
下一切片 A9.3 为生产弱网压力及协议剩余边界，之后 Windows 原生控制台
和跨平台发行演练；不提前冻结协议、修改版本或发布。

**E13.1-A9.3a v0.14.0 生产邀请独立控制 TCP 弱网与断连（候选，2026-12-10）**：
A9.2 的 PR #44 准确 head e062189a9c66d2ac0a5d2832696b7f89c3bd18f4
普通 CI 20/20、PAKE CI 4/4、Linux/macOS 真实四项资源压力均通过，
经 Rebase 合并 main 9a45dde88eb032d38a2e8d0cfbfaa5a2e969a4a4，Git Tree 一致。
已有直接 Ticket UDP opt-in fixture 和全进程暂停测试不能替代
独立控制/数据平面故障证据。
新增 stdlib 回环 TCP fixture，IPv4 监听与原 IPv6 sender 同一数值端口，
保持 Offer/可信 pin/加密 Envelope/Ticket 原字节，不转发或改写 QUIC 数据。
小块写入延迟、可观测 receiver→sender 暂停和真实 TCP EOF；
根正式及独立候选 POSIX 双终端新增两场景：原 QUIC 完成时延迟签名 Receipt，
发送端保持等待直至真实回执验证；实际部分接收时断开控制 TCP，
双方失败、一次 Core、无成功回执/导出、保留部分缓存及发送资源清理。
本地实际 TCP 自检 5/5、历史 A6 二进制真实认证及文件交付兼容性、
178 文件/协议向量/语法检查通过；新准确 head 两个场景仍待完整 CI。
仅测试与文档，不改生产协议、限额、密码参数、依赖、锁文件或版本。
详见 [41-invitation-control-network.md](../../41-invitation-control-network.md)。
下一切片 A9.3b 为独立数据 QUIC 故障，后续 Windows 原生控制台与发行验收；
不提前冻结或发布。

**E13.1-A9.3b v0.14.0 生产邀请独立 QUIC 数据链路弱网验收（候选，2026-12-10）**：
A9.3a PR #45 准确 head 1edc615c3a988d0cdcd747f949ff481e72b0365c
普通 CI 20/20、PAKE CI 4/4、Linux x86_64/ARM64/macOS ARM64
实际控制 TCP 延迟及断连均通过，Rebase 合并 main
2b1e5c455d8803d6c867c90363a3cd076e991c28，Git Tree 一致。
新增 Linux 双独立 network namespace、专用 veth/netem，
实际控制 TCP 通过不同 namespace 的 loopback socket 字节透明转发，
原 QUIC Ticket 与协议不变、无主机网络故障；应用进程以非 root 及
无 capability 方式运行。新增当前 CLI 双向 25 ms/5% 实际随机 loss、
部分传输后双向 100% loss 4 s 再恢复及一次签名恢复测试，核对
真实 qdisc packet/byte/drop、实际输出/回执/缓存/资源结算。
Sprite 实际 UDP 延迟/断网及独立 TCP 自检通过；历史 A6 CLI 实际
4 MiB+13 交付兼容性通过，最终 sender 162、receiver 75 drops；
该证据非当前新 head 的恢复运行验收。
选择仅在现有 Linux GNU stable CI 新增有界真机专项，不静默 skip；
180 文件/格式/向量/语法通过，最新完整 CI 及两项新运行仍待验收。
不修改生产协议、依赖、锁文件或版本。详见
[42-invitation-quic-network.md](../../42-invitation-quic-network.md)。
下一步继续剩余生产安全边界、Windows 原生终端与发行验收；
其他系统和跨设备的独立数据故障仍有证据缺口，不提前发布。

**E13.1-A9.3b 独立 QUIC 断网恢复修复（候选，2026-12-10）**：
PR #46 首个准确 head 6a9f17a9e08c5174ed8e3c99a1181f63a779722c
普通 CI 19/20、PAKE CI 4/4；当前正式 CLI 25 ms/5% loss 实际通过
（发送 112、接收 65 drops），4 秒独立数据断网恢复接收退出 4，原日志
不足以确认唯一根因。审查发现本地 endpoint 关闭不等于原发送 provider
已收到 ConnectionClosed；若旧连接仍占唯一槽，立即启动恢复可能被拒绝。
新增真实 provider capacity 只读观察、原签名请求验证及消费后等待原
Worker 的实际槽位释放再发 Grant；持续检查原 control/stop/revoke/deadline，
不扩大 max_receivers=1、不提早释放旧连接、不重发许可、不延长期限。
新增实际 QUIC slot 观察和事件通道容量回归、脱敏 enum 错误诊断及
故障 fixture 摘要，严格验证一次 Request/Grant/Receipt 实际控制字节增量。
本地格式/180 文件/协议向量/真实隔离网络自检通过，整包 Cargo I/O
超时 124；最新完整 CI 与实际断网恢复待验收。详见
[42-invitation-quic-network.md](../../42-invitation-quic-network.md) 第 4 节。
不提前合并、冻结协议或发布。

**E13.1-A9.4 v0.14.0 签名恢复许可等待期间的安全边界（候选，2026-12-10）**：
A9.3b 的 PR #46 准确修复 head bdbcec2c4db596b46dcf043200ccf3a0d451ddb3
普通 CI 20/20（原两个平台失败作业同 head 复验通过）、PAKE CI 4/4，
Linux stable 真实独立 QUIC 25 ms/5% loss 与四秒断网签名恢复、
控制流 (146,73) 及实际文件/资源结算通过；Rebase 合并 main
4e1ebb7bc7b993b3231b32b3fec6b5a95c7f68af，Git Tree 一致。
新增原生产 Worker busy-slot 专项，独立真实接收进程在实际 partial
Core 仍持有数据连接时刻意签名请求，验证 sender 真实观察旧连接槽仍忙
且未发 Grant，随后分别验证实际 release、revoke、TCP EOF、原 TTL
expiry；严格核对原终态、无导出/二次 Core、实际 join 和资源归零。
仅 cfg(test) 只读观察位与测试，不改生产授权、限额、协议、密码参数、
依赖、锁文件或版本。Rust 1.91/1.99.1 生命周期各 32/32、181 文件/
格式/协议向量通过；整包本地 Cargo I/O 超时 124，新增场景待完整 CI。
详见 [43-invitation-grant-slot-boundaries.md](../../43-invitation-grant-slot-boundaries.md)。
继续剩余普通安全审查、Windows 原生控制台与五目标发行验收，
不提前冻结协议或发布。

**E13.1-A10 v0.14.0 Windows 原生控制台交互验收（候选，2026-12-10）**：
A9.4 的 PR #47 准确 head 723234a5acb632ea34449c792de7e9b15dd46d1b
普通 CI 20/20、PAKE CI 4/4，真实连接释放/revoke/TCP EOF/expiry
四场景通过，经 Rebase 合并 main f35cefb57d2c02ddc3983eb5ae518fd26ea9bcd6，
Git Tree 一致。新增 Windows 系统 ConPTY/STARTUPINFOEX native console
fixture，独立 in-console observer 使用 GetConsoleMode 验证原真实
CLI 的 stdin/stdout/stderr 模式恢复，专用 kill-on-close Job Object
回收实际子进程；隐藏输入、双边批准、普通/空文件、单方/双方 opt-in、
拒绝/错误 pin/code、取消/过期、缓存隔离与大小写路径。
现有 MSVC/GNU stable 与独立候选 Windows job 新增必执行 native smoke，
不跳过现有 POSIX/独立 QUIC 门禁。仅测试与 CI，不修改生产行为、
协议、依赖或锁文件。本地 Python AST、VT 字节检查、实际网络夹具、
历史 POSIX CLI 兼容性及 183 文件/格式/协议向量通过；
无 Windows 内核，最新真实 native console 待远端验收。
详见 [44-invitation-windows-console.md](../../44-invitation-windows-console.md)。
完成后汇总剩余普通安全审查、进入五目标无上传发行演练及版本收敛；
不提前冻结、创建 Tag 或 Release。

**E13.1-A11.1 v0.14.0 最终安全审查：发送资源严格结算（候选，2026-12-10）**：
A10 PR #48 准确 head f62436dc4994a4e1582e4025808b7cb64f825753
普通 CI 20/20、PAKE CI 4/4、Windows MSVC/GNU 与独立候选真实
原生控制台交互全部通过，Rebase 合并 main
0d33c6c1d99526fbaa303b6e13d70d44e383ea4f，Git Tree 一致。
审查发现旧 sender cleanup 仅记录目录删除错误并返回路由关闭结果；
邀请 Worker 不应把该情况报告为完整结算成功。
新增 checked close/cancel 组合接缝，路由关闭与实际目录删除均须
成功，失败固定 Internal/Finalizing Failed、原 Worker.join 关闭
budget；保持原公开直接 Ticket 关闭行为、NotFound 幂等和原关闭期限。
新增两个实际 Core/文件系统清理错误回归；Rust 1.91/1.99.1 的
独立实际 NotADirectory 探针与 183 文件/格式/向量通过，完整新
Core 运行待最新 CI。上游 store.shutdown 日志型错误边界不变。
详见 [45-invitation-checked-settlement.md](../../45-invitation-checked-settlement.md)。
下一步收敛安全证据，统一版本与双语说明，五目标无上传发行演练；
正式 Tag 尚不存在，immutable release 设置仍需有权核验，不提前发布。

**E13.1-A11.2 v0.14.0 版本收敛与五目标无上传发行演练（候选，2026-12-10）**：
A11.1 PR #49 准确 head 1429ecf7fe4a9247e825af1dd5b6274afe70945d
普通 CI 20/20、PAKE CI 4/4、实际 checked close/cancel/弱网回归通过，
Rebase 合并 main 0eb797d2fc8fbe033cae37d07e9a9d0c2842b178，Git Tree 一致。
根版本及三个锁中本地 sendmer 统一 0.14.0，第三方依赖保持不变；
双语 README/发行说明和准确 commit 无 tag 说明生成，安装示例明确待正式
Release 后使用。新增只读 release-rehearsal workflow，确切 SHA 的五目标
原构建/归档/Syft/SHA-256/SBOM 命令同正式 release，归档实际 version/help、
Linux ARM64 cross+QEMU、crate dry-run、无外部资产上传。
Cosign 3.1.4 一次性本地 key、空签名配置及信任根，真实本地 archive/SBOM/
SLSA v1 proof 与篡改拒绝，不作正式 OIDC/透明日志/安装验收。
本地实际无网络 Cosign 合成资产、三个 locked metadata、actionlint、
186 文件/格式/协议、版本/发行说明及五目标资产契约通过；
最新常规/PAKE CI 和无上传演练 8 个作业仍待验收。
首轮准确 head 77e349d593daa8f0dd7384bf7be0d657152becc2 普通 20/20、
PAKE 4/4，crate dry-run 及 Linux 双目标/macOS 实际归档、本地信任通过；
Windows 双目标仅因共享 metadata CRLF 残留失败，汇总门禁失败。
原命令实际 CRLF 复现后同步修复正式/演练打包，要求完整 4 行 LF metadata
和完整 NOTICE；原正式签名、安装器、依赖及版本不变。新 head 待三套 CI。
详见 [46-v014-release-convergence.md](../../46-v014-release-convergence.md)。
不提前创建 Tag/Release；正式 immutable 设置、发布授权及正式资产签名/
provenance/安装仍是独立门禁。

T13.1 输入评估见 [`04-text-batch-input-evaluation.md`](../../04-text-batch-input-evaluation.md)。当前
已冻结 UTF-8 字节规则、链接处理、`shared-text.txt` 映射、批量 TM1 复用、历史脱敏和验收条件。
1 MiB 单条文本候选上限仍需安全评审和真实窗口性能测试后冻结。

I13.1 互通与移动端评估见 [`05-interoperability-mobile-evaluation.md`](../../05-interoperability-mobile-evaluation.md)。
当前结论是先做 LocalSend discovery 只读适配器和 QR 回退，移动端先验收前台单次传输。完整
LocalSend transfer、移动端后台恢复和跨平台发布仍需独立立项与真实设备矩阵。
A13.1 局域网发现适配器评估见 [`06-local-discovery-adapter-evaluation.md`](../../06-local-discovery-adapter-evaluation.md)。
首批候选范围为 IPv4 multicast、HTTP 回退、手工地址和 QR，安全评审和真实设备矩阵通过后再进入实现。

E13.1 指纹向量和 CI 校验步骤已由 [GitHub Actions run 47930605161](https://github.com/bruceblink/sendmer/actions/runs/47930605161)
回读通过，运行提交为 `d7213e6`。Windows MSVC/GNU、Linux x86_64/ARM64、macOS ARM64 和
Rust 1.91 API contract 作业均完成；macOS ARM64 nightly 重跑也已纳入该次结果。
