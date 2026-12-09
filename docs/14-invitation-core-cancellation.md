# E13.1-A 已授权真实 Core 会话取消联动候选契约

状态：隔离测试候选，尚待当前提交的跨平台 CI 与普通审查。
基线为 PR #29 Rebase 合并后的主线 82e321b58db0f5fc14d0fe93daa37328212cc28f，
合并后常规 CI 48206397366 20/20、PAKE CI 48206397358 4/4 均通过。

## 1. 适用范围

复用已有 ListenerOwner、SenderOwner、Registry、Gate、SMI3 及 Core 公开 API。
可信本地测试配置可为预配路由关联真实合成文件分享；接收者仍需通过密码认证、
双方确认及一次性授权，解密真实 Ticket 并校验摘要中的根 hash、文件数和精确载荷大小，
才能调用 receive_with_limits_and_cancellation。不得从网络输入选择本地文件或取消策略。

正常真实 Ticket fixture 仍使用 131,085 字节，精确配额不变。
取消场景另用固定合成文件 2,097,165 字节、128 KiB/s 上传速率和独立有界重试配置，
文件配额仍为 1，字节配额严格等于此合成文件长度；不扩大任何生产资源限制。
不修改生产 Core、公开 API、根项目依赖、锁文件、PAKE 算法或 SMI3 帧。

## 2. 取消与资源所有权

接收端持有本地 watch 取消发送端，并向现有 Core 公开接口传入接收端。
本地截止时间到达时请求协作取消并等待 Core 返回，不直接丢弃 receive future。
若 Core 已赢得完成竞争并成功导出，则保留其真实成功结果；不宣称固定的硬关闭时限。
本切片的动态测试覆盖实际部分传输后的主动取消，不独立宣称截止时间竞争已经穷尽验证。

发送方关闭 ListenerOwner 时先停止监听、关闭 Registry、shutdown 控制 socket 并 join。
在实际交付后、等待签名回执的发送工作收到关闭错误，调用既有 Share.finish(false)，
实际执行 SendHandle.cancel。发送方不能以控制 TCP 关闭代替 Core 资源回收。
接收方主动取消通过现有 Core cleanup 返回错误，不产生成功回执；发送工作随后取消分享。
发送方关闭时不替独立接收进程伪造主动取消，接收者必须观察真实传输失败。
没有新增网络取消帧，不宣称已经交付的 bearer Ticket 可被从远端回收。
单邀请定向撤销、独立接收进程主动取消信号的生产传播、KSF 抢占及发送准备阶段取消
仍须独立设计。当前仅验证受控接收方取消、发送方整体关闭以及被拒绝的再次交付。

## 3. 真实验证设计与初次失败

最初将发送方和接收方置于同一进程的两个线程，实际出现 ConnectionFailed / Connecting，
两项测试均未达到部分进度并失败。源码 src/core/transport/identity.rs 说明默认 Core
端点身份在一个进程中复用。该失败没有通过扩大超时、放宽断言或改变生产身份机制掩盖。
修正后沿用既有子进程 fixture 入口，接收进程通过私有 stdin 获取预固定的测试上下文与
合成签名密钥，不接收 Ticket 或生产秘密，并清除 IROH_SECRET 环境覆盖。
发送所有者仍由父进程独占管理。受控本地目录的 progress/terminal 文件只记录测试证据，
不传递 bearer Ticket，不作为生产控制或安全凭证。

每种 Legacy/TM1 模式分别验证：

- 接收端在观察到 processed >= 256 KiB 且未完成时发起本地 watch 取消，
  真实接收结果为 Cancelled；发送方关闭实际分享，且同一邀请重新连接被拒绝。
- 发送方在接收端达到实际部分进度后关闭所有者并 join，
  实际发送方终态为 Cancelled；独立接收方观察到可重试的传输失败，
  不请求接收方主动取消。Sprite 本次失败类别为 TransferInterrupted / Transferring。

每个场景检查发送/接收终态数量与类别，输出目录为空，持久缓存 manifest.json、
blobs.db 保留，prune 观察到 1 个保留条目、0 个活动条目，并按实际发送根 hash 重开 FsStore。
断言数据未完整、已下载字节至少 128 KiB、缺失请求不同于全量请求，再显式关闭重开的 Store。
这里的持久范围检查不是恢复后完整导出测试，也不声称物理断电持久性或独立发送目录删除实测。

## 4. Sprite 实测证据

2026-12-09，sendmer-shutdown-20261126，Linux x86_64 / Rust 1.99.1：

- 修正后新增测试 2/2，共四个真实场景。
- 新增测试连续三轮复验，各轮 2/2，共 12/12 场景通过。
- 完整隔离 PAKE 专项 56 项通过、0 失败、1 项原有子进程入口 ignored。
- 专项严格 Clippy、主项目及专项 Rustfmt、Rust 1.91.0 专项 Rustfmt、代码规模门禁
  （130 文件，600/120 限制）、5 项门禁自测、4 个邀请样本与 1 个指纹向量、diff --check 通过。

日志 SHA-256：

- 首次修正后成功：ef023cdcbe630c376fa25fea5b8d7b32f6755167f55fb0196724590d38aa91ab
- 复验 1：c07baef086fc19c5897d11071d04f9984036a4b27213af1ebae375631729641e
- 复验 2：7b432d6675106714c2e9abe065994104f9fca86fb6f7eee20799398ca31fdfe7
- 复验 3：c6bcfe82fdf784c417b65495d4b25632c9ad8d68e73a1a71320afafdf703eaa6
- 完整专项：cd3f18ffda615ab233e9a12804b63b03c958d61e5c17fae1422b0ed2304b30ef
- 专项 Clippy：80bcc134396ce914d20d4d59a1839f9363780526fa7cf92ff9cf7572d4eaa8d1

复验命令：

    cargo test --locked --manifest-path tests/pake-prototype/Cargo.toml --test exchange listener_live_core_ -- --nocapture
    cargo test --locked --manifest-path tests/pake-prototype/Cargo.toml --test exchange -- --nocapture
    cargo clippy --locked --manifest-path tests/pake-prototype/Cargo.toml --all-targets -- -D warnings

根项目源码、测试、依赖与锁文件不变，未将旧主线的完整工作区本机测试冒称为本候选重跑。
Rust 1.91 原生测试及其他平台、当前候选常规/专项 CI 与普通审查仍为合并门禁。
不引入生产监听器、网络洪泛实验、资源基准或发行版本；不得跳过测试。


## 5. Windows 原生 CI 阻塞与终态证据修订（2026-12-09）

原候选 00f2b2d580912c8d02dbeec734bef0fe0ce5facc 的常规 CI 48208776841
20/20 通过；PAKE CI 48208776805 的 Linux stable、Rust 1.91 与 macOS 通过，
Windows job 147979347118 为 55 项通过、1 项失败、1 项原有忽略。
失败为 sender-owner close 场景的 receiver-terminal 文件缺失；原 fixture 将证据
错误与实际 Core 错误均映射为 Core，导致该次日志不足以确认 Windows 原因。
不能将失败认定为偶发，不能仅凭 Linux 通过合并。

修订将 Evidence 与实际 Core 返回值分离；子进程转发不含 Ticket、文件路径或
错误链的稳定诊断字段，包括实际返回值、终态类别与数量、部分进度及绑定状态。
截止时间请求协作取消后，只有实际取消结果映射为 Timeout；已发生的真实传输
失败在 cleanup 跨过本地截止时间时保留 Core 分类。正常完成仍按真实成功处理。
证据校验同时要求实际返回和终态符合预期，明确拒绝以成功完成、本地看门狗取消、
缺失终态或不匹配终态冒充发送方中断。未修改生产 Core、原有传输断言、超时、
文件大小、上传速率或资源限制。

修订后 Sprite Linux x86_64 / Rust 1.99.1 完整 PAKE 57 项通过、0 失败、
1 项原有子进程入口 ignored，四种真实取消场景通过，新增证据拒绝回归通过。
严格专项 Clippy、主项目及专项格式检查、Rust 1.91.0 专项格式、代码规模门禁、
门禁自测、邀请设计向量与 diff --check 通过。
完整测试日志 SHA-256：1f41cfb9085f88192e042dc71a826deace28cfe0f744cd93a602df67d83b78be。
Clippy 日志 SHA-256：1b8e387dd3a7913ba455e0635f451a6bf8af8de43efc9994197206a4fab21e32。
Windows 原始失败根因仍待原生复验；新 head 全部 CI 与普通代码审查为合并门禁。


## 6. 解除 Core 取消对控制连接阻塞的依赖（2026-12-09）

诊断修订 head 5830e72380ca6c18a2acf42d0ed812120d282287 的常规 CI
48211547939 20/20 通过，PAKE CI 48211547897 为 3/4。
Windows job 147988773905 新增诊断明确记录：
mode=owner_close result=Ok(()) terminal=completed count=1 partial=true bound=true。
Windows 接收者实际完成导出；原失败不是单纯的证据文件问题。
此前的 Share.finish(false) 依赖阻塞 SMI3 I/O 返回后才能调用 SendHandle.cancel。
该依赖形成可审查的取消传播缺陷，但尚不能单凭 Windows 日志确定底层阻塞、
调度及数据缓冲中哪一项决定了该次失败。

本修订为每个 Worker 创建独立 watch 信号。SenderOwner.close 先关闭 Registry，
随后向所有受管 Worker 发出 stop，再调用 socket shutdown 并 join。
Share 在实际 SendHandle 就绪后启动单独的 Core 资源任务。该任务直接响应 stop
或正常结束决定，stop 优先于同时就绪的正常结束决定；从 Option 中唯一取走
SendHandle，调用既有 cancel 或 close；不等待控制 TCP 读取结束，不持锁执行 Core I/O。
仅既有双方确认及一次性授权后的路径可读取 Ticket；已取消并取走 handle 时拒绝读取。
正常结束、失败、Drop 均回收资源任务。若 cleanup 跨过原 20 秒观察期限，返回
Timeout 并等待实际任务结束，不脱离或强行中止 cleanup，不宣称硬关闭时间上限。
发送准备阶段仍不宣称可抢占。控制 Wire 的受管读写以 100 ms 等待片检查 stop，
继续使用原绝对截止时间；未改变其他 Wire 的行为或 SMI3 帧格式。
保留所有实际传输失败、终态、持久缓存、无导出与重复授权断言；
未扩大文件大小、上传速率、原绝对截止时间或生产资源上限。
接收方若已经完成，仍不得作为本取消回归通过。

独立新增回归：无 socket shutdown 时 stop 中断控制读；
无控制连接或正常结束决定时 stop 使真实 SendHandle 取消并结束任务，且拒绝再读 Ticket。
保留 Legacy/TM1 四种真实场景，新增稳定部分进度字节诊断。

Sprite Linux x86_64 / Rust 1.99.1：独立回归 2/2、真实取消 2/2（四场景）、
完整 PAKE 59 项通过、0 失败、1 项原有子进程入口 ignored；
专项严格 Clippy、主项目及专项 Rustfmt、Rust 1.91.0 专项 Rustfmt、代码规模门禁
131 文件、5 项门禁自测、4 个邀请样本和 1 个指纹向量、diff --check 通过。
首次重构编译缺 SUMMARY_BYTES 导入，已修正并完整复验。实测日志 SHA-256：

- 独立 stop 回归：c80986e180464b44da85b45af6fec9e99525b472d1798778e4bfbc463a083a25
- 实际取消回归：85d0eaa141c67a1d6e0afaa3f5f68c7eaf8fdcf8097f6d44d24fd6f1f64ae33f
- 完整 PAKE：03f537b32e1c0fc1d460240b2807263055e6636103b54f5f9eccf982fef7bc79
- 严格 Clippy：ecb62f36e3e1624a79d3028813ecdb23622cc8166ad8cae3a6136b843b0f597f

所有修改在隔离原型与文档内，生产 Core、公开 API、依赖和锁文件保持不变。
Windows 原生通过证据仍必须来自准确的新 head，不用 Sprite 通过替代。


## 7. PR #30 合并验收（2026-12-09）

最终 head 63f4244137e70a96296d6bcf59149d09865e30fb 的常规 CI
48216263964 20/20、专项 CI 48216263882 4/4 通过。Windows job 148004764979
验证实际 Legacy/TM1 发送方关闭后发生可重试 TransferInterrupted，
59 项通过、0 失败、1 项原有子进程入口 ignored。Sprite 在相同代码树
07777612177c6bf6c83d2d7b488e5aaa9b788a91 上重跑完整根工作区：
313 项通过、0 失败、3 项原有忽略；根 Clippy 与无默认特性检查通过；
三轮真实取消复验 12/12 场景通过。普通代码审查完成。
[PR #30](https://github.com/bruceblink/sendmer/pull/30) 已 Rebase 合并至
86bb5d729b16435fb24132b3e14d0221206a8854，主线树与实测树一致。

合并后专项 CI 48217597714 4/4 通过；常规 CI 48217597683 首次为 19/20。
Windows MSVC Beta job 148009319804 的持久缓存缺失范围测试记录了 3 个
初始请求（预期 2），已触发原 Job 复跑，原因尚未确定。不得放宽请求计数
或范围断言；该主线复验必须通过后方可合并后续候选。后续定向撤销候选见
[15-invitation-targeted-revocation.md](15-invitation-targeted-revocation.md)。
