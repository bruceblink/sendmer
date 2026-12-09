# E13.1-A 同一授权会话缓存恢复候选契约

状态：PR #33 隔离切片已验收并 Rebase 合并；生产恢复适配器仍未验收。
基线 PR #32 已验收并 Rebase 合并至 9fafab2629d684234d3b79167d445551dfa71c79；
合并前常规 CI 48222523941 20/20、PAKE CI 48222523363 4/4；
合并后常规 CI 48223747201 20/20、PAKE CI 48223747248 4/4 均通过。

## 1. 目标和授权边界

仅使用原隔离测试包、共享 Registry 和现有公开 Core API。
新增可信本地恢复测试模式，固定 1,048,589 字节合成文件、128 KiB/s 既有测试限速，
文件配额为 1，字节配额严格等于已批准摘要。
正常、取消及并发 survivor fixture 的数据和断言保持不变。
不新增生产 Core、公开 API、依赖、锁文件、SMI3 帧或生产资源上限。

恢复发生于 receiver_protocol 持有原解密 Ticket 的同一调用范围内。
两次 Core 操作顺序执行，均使用原借用 Ticket 的同一文本和同一 ReceiveLimits、
输出目录与缓存目录；不创建新授权或再次请求 Ticket。
第一次仅允许可信本地部分进度触发的主动取消作为本切片恢复前提；
看门狗、其他错误、缺失或非法终态不得作为恢复许可。
每次 Core 操作使用独立 watch 通道和 TransferEventStreamValidator，
检查实际 Core 返回、合法互斥终态及各自 Core 事件会话 ID。
同一邀请授权交互不等于两次 Core 操作具有相同事件会话 ID。

第一次取消并返回后，检查输出目录为空、持久缓存存在且未被占用，
重新打开 FsStore，核验已验证数据至少 128 KiB、未完整、缺失请求不是全量请求。
检查 Store 关闭后，才允许第二次 Core 调用。最多一次恢复。
两次操作、局部观察屏障共用原 20 秒 Core 预算与原控制连接绝对截止时间中较早者；
到达期限请求协作取消并等待清理，不启动额外恢复，不承诺硬关闭时限。
成功必须通过完整输出字节比较、缓存条目清理、合法 Completed 终态，
再经既有签名回执令原邀请进入 Used。

发送方在两次 Core 操作期间始终保留原 Accepted(active=true) 交付义务与原 Share。
不引入未经验证的远端 CoreOutcome，不开放 sender-side Registry.retry 转换，
不把第一次接收取消解释为第二次邀请交付。
仅验证同一接收进程内的本地恢复，不支持进程退出后的 Ticket 恢复、重新 PAKE、
设备更换、长期挂起或生产恢复授权。

## 2. 撤销及测试编排

测试在第一次 Core 已结算并完成真实缓存检查后，通过本地文件屏障暂停接收者。
屏障不携带 Ticket 或授权凭证，不作为生产接口。
正常路径在暂停时验证重复连接不能准入 PAKE，随后释放观察屏障。
撤销路径由可信父所有者撤销原邀请并 join 发送 Worker，确认原 provider 关闭。
释放屏障后，原控制连接的 EOF 阻止第二次 Core 调用；验证未出现第二次调用标记，
输出为空，原持久缓存仍可打开，已验证字节数不变，重放仍被拒绝。

第二次 Core 调用前检查原 Wire 剩余时间与非阻塞 peek：
EOF、异常及意外字节失败关闭；WouldBlock 仅表示当前没有待接收数据，
不构成远端 Registry 状态的认证证明。检查和调用之间仍可能发生撤销；
本切片不宣称穷尽撤销竞争或撤回已交付的 bearer Ticket。
原发送所有者独立 stop 与 Core 取消机制继续生效。

## 3. 实际 Sprite 验收（2026-12-09）

环境：sendmer-shutdown-20261126，Linux x86_64，Rust 1.99.1。

新增两项测试均覆盖 Legacy Collection 与 TM1，合计四个真实场景：
正常恢复两种格式、撤销后拒绝再次调用两种格式。
首轮 2/2、最终复验 2/2；完整 PAKE 69 项通过、0 失败、1 项原有子进程入口 ignored。
两种正常恢复场景首轮实际重开缓存的已验证 collection 字节分别为
262,239 与 262,702；最终完整专项同值，复验 TM1 为 262,701。
这些是 FsStore.local_bytes() 的实际 collection 观测值，可能含元数据，
不是用户载荷字节或网络节省量。证明真实部分缓存重开和最终恢复导出；
未捕获 provider 侧精确缺失范围请求，不将 local.missing() 等同于实际线上请求。
现有独立缺失范围证据测试保持不变。

专项严格 Clippy、主项目 Rustfmt、两套工具链专项 Rustfmt、
134 个文件代码规模门禁（600/120）、5 项门禁自测、4 个邀请样本和 1 个指纹向量、
Git diff --check 均通过。

日志 SHA-256：

- 首轮：502b2dd434af995627644ac2189d07da2c132979a8d6e15261719cb2561db0e9
- 完整专项：2313a7250325e6bcd915faf503dd58dc3fd2f49da22ed7d74ba5e4f00be0d329
- 复验：ec05caf77e99b6bf51d8a7000d9dcf7f3c1e2335585ac4365ad02ea93ab8805a
- Clippy：386dbb704ce9dd373ccf1ec87c05005f2f02f1fef6180cde6aa6d71af3041db7

复验命令：

    cargo test --locked --manifest-path tests/pake-prototype/Cargo.toml --test exchange same_session_resume_ -- --nocapture
    cargo test --locked --manifest-path tests/pake-prototype/Cargo.toml --test exchange -- --nocapture
    cargo clippy --locked --manifest-path tests/pake-prototype/Cargo.toml --all-targets -- -D warnings

根工作区 313 项实测属于已合并 PR #32 基线，本候选未重跑完整根工作区。
必须以准确候选提交常规 CI、原生 PAKE CI（含 Rust 1.91、macOS、Windows）
及普通代码审查验收，不绕过门禁，不发布版本。


## 4. 合并验收（2026-12-09）

PR #33 最终 head 62033382de454e4e7b1a008da0d34307a6928782 的
常规 CI 48225159870 20/20、PAKE CI 48225159913 4/4 通过。
Windows 原生 job 148034932279：69 项通过、0 失败、1 项原有子进程入口 ignored；
实际 Legacy/TM1 恢复和撤销回归通过。Sprite 精确代码树
35a5c5d8ea9f5b6572a52edd55b8eb37dc087766 上追加完整根工作区
313 项通过、0 失败、3 项原有 ignored，根严格 Clippy 和无默认特性检查通过。
日志 SHA-256：

- 根测试：58c729b56748036a993fe312c94a0a8af2c6457e24a1b8b8b0b09e487cd42645
- 根 Clippy：1f5852af1ed7025b5728e842e3c3c2f5d2f720d25557d84c38f1ffda99719c59
- 无默认特性：167c1d3b51c6d52dbed60f481e5051bd1e469f6ffa9200092b0ec6c78ac850eb

普通代码审查完成，[PR #33](https://github.com/bruceblink/sendmer/pull/33)
已 Rebase 合并至 3706c467b53f9e3395eb44c4042f8a01ea64ed42；
主线树与 Sprite 实测树一致。合并后常规 CI 48226271226 20/20、
PAKE CI 48226271213 4/4 均通过。
下一切片用发送方签名许可替换仅凭原控制 socket 存活的恢复授权判断，
见 [18-invitation-signed-resume-grant.md](18-invitation-signed-resume-grant.md)。
