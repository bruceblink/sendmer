# E13.1-A2 v0.14.0 手工地址 TCP 控制与资源所有权候选契约

状态：独立候选库实际 TCP 控制切片，待准确提交的完整跨平台 CI 与普通设计/代码审查。
本轮唯一正式发行目标 v0.14.0，范围及后续门禁以 MAINLINE.md 第 0 节为准。
基线 PR #40 已验收并 Rebase 合并至 ee877a61cbbf95b662eb6e3dd10456a916b5c2c3，
合并前常规 CI 48269497138 20/20、PAKE CI 48269496880 4/4，
合并后常规 CI 48272457259 20/20、PAKE CI 48272457028 4/4 均通过。

## 1. 实际控制连接

新增 adapters/invitation/src/control.rs 及 budget/wire 模块。
ControlOwner 是可信宿主的单服务所有者，持有原 AdmissionOwner 和传输预算。
listen 显式绑定本地 SocketAddr，端口 0 使用操作系统分配的实际端口，
再生成原发布记录、公开 offer 和六词；不自动开放通配地址或进行发现。
PublishedControl 持有原 TcpListener、PublishedInvitation、定向停止标志；
poll 为一次非阻塞 accept，调用方负责有界调度，返回唯一 Incoming。
connect 使用显式手工 SocketAddr 和独立可信来源的完整 32 字节 pin，
拒绝网络自报 pin、端口不匹配、无效 offer、过期或超长剩余期限。
双方执行原实际签名 PAKE、MAC、Ready 和摘要/确认状态机；
不是将内存夹具当作网络测试。无新增密码算法或依赖。

沿用原 SMI3 帧头：magic 4、kind 1、body length u32 BE，共 9 字节。
本 schema-2 offer 路径的候选消息顺序及精确正文长度：

    sender -> receiver: Offer(13) 128
    receiver -> sender: Hello(14) 80
    receiver -> sender: ReceiverShare(1) 129
    sender -> receiver: SenderShare(2) 129
    receiver -> sender: ReceiverMac(3) 32
    sender -> receiver: SenderMac(4) 32
    receiver -> sender: Ready(5) 64
    sender -> receiver: Summary(9) 78 (12 nonce + 50 plaintext + 16 tag)
    sender -> receiver: SenderApproval(7) 65
    receiver -> sender: ReceiverApproval(8) 65

只接受当前预期类型、精确长度和顺序；头部通过后才读固定栈数组正文。
不按网络长度分配，不读取未知/超长正文。原隔离 PAKE fixture 的旧控制编排保留，
本路径尚未冻结或开放生产 CLI，不声称与旧测试 fixture wire 可直接互操作。
公开 offer 不包含秘密；原签名、AEAD、Context、短口令及摘要格式不变。
不新增 Ticket、receipt 或 resume frame 的正常候选处理。

## 2. 连接及认证资源

每个可信 ControlOwner 的入站/出站合计最多四个活动连接；
入站在 accept 前取得许可，WouldBlock/Interrupted/错误时释放；
出站在 connect 前取得许可。超限不创建额外应用 socket 或 worker。
连接许可随唯一 Wire 移动，实际 socket 关闭/释放后才释放许可。
操作系统 backlog、多个服务所有者及其他进程不受该应用预算约束。
本模块不创建后台线程；可信宿主须复用单一 owner 并管理实际 worker 调度与 join。
发布记录仍受原 Registry 64 记录限制；未增加预认证 IP 限流。

同一 owner 的发送/接收 KSF 合计预算 128 MiB（64 MiB/工作，最多两个）。
发送路径还须通过原 Registry 的签名验证、每邀请及全局准入/失败计数；
接收路径在验证外部 pin 和 offer 后取得共享 KSF 许可，才执行实际 Argon2id。
两角色许可覆盖实际认证工作及等待 MAC/Ready；成功结算或实际失败退出才释放。
停止请求、过期、close/revoke 不直接重置活动计数。
预算不是硬 RSS 上限，也不限制调用者绕过本 owner 使用未冻结低层接口；
正式 CLI 必须仅走受控入口。

## 3. 期限与关闭

出站 connect 最长 5 秒；认证阶段从 accept/connect 开始最多 30 秒，
并受原发布绝对单调 deadline 或接收端本地估计的更短期限约束。
认证成功后使用原会话绝对期限，不从认证完成时重新计时。
接收端从公开 expires_at_ms 计算本地剩余时间（最多 30 分钟），
发送 Registry 仍是最终权威。接收端估计不延长发送期限。
所有实际 socket I/O 使用单一非阻塞所有者，每次部分读写前后检查停止与期限；
WouldBlock 最多等待 10 ms 或更短剩余时间后复查，Interrupted 不续期。
不依赖跨平台阻塞 socket shutdown 唤醒行为；无忙循环或网络控制的无限等待。
错误/EOF/超时导致消耗式状态退出、socket 关闭和许可回收。
close 阻止新许可并撤销原 Registry；定向 revoke 只停止对应 publication。
持有但未继续调用的对象仍占用资源，须由宿主释放；监听 socket 在发布对象释放时关闭。
不宣称 close 是 worker join、可抢占同步 Argon2/本地回调、或硬实时关闭。
后续 Core owner 仍需实际取消/晚到 handle 回收与 worker 结算证据。

## 4. 确认与授权边界

SenderControl 与 ReceiverControl 保留实际认证对象和同一原连接。
SenderControl.confirm 接受可信本地摘要及明确回调；
ReceiverControl.confirm 严格解密、验证本地最大字节数和发送者签名后才调用本地回调。
成功返回 SenderReservation（原 Authorized）或 ReceiverReservation（原本地允许）；
两者均持有原连接。接收者本地允许不证明发送者已接受或实际交付。
检查原 socket 可观察 EOF/意外字节和原期限，不能证明远程状态或原子撤销。
无默认允许、无实际人机 UI、无应用密钥/Ticket/Core handle 暴露。
本切片摘要仍由可信宿主提供；下一切片必须绑定实际导入快照及 SendHandle。
当前不允许正式生产传输或发布 v0.14.0。

## 5. 实测与验收

新增十一项独立库回归，包含真实 loopback TCP 的签名 PAKE 与双方确认，
错误可信 pin、错误六词、任一方拒绝、跨发布连接容量及出站拒绝、
共享 KSF 预算、超长/错序帧头、部分帧撤销与绝对期限、实际 sender KSF
等待 MAC 时断开、实际 receiver KSF 等待 sender share 时 owner close。
成功授权时双方仍持有原连接许可；定向撤销不提前释放活动连接。
实际 receiver/sender KSF 许可测试在真实协议边界观察持有计数，
不宣称测得 Argon2 物理 RSS 或强制抢占。
Sprite Linux x86_64，Rust 1.99.1/1.91.0 独立库各 71 项通过、0 失败、0 忽略，
两套严格 Clippy 通过。首次测试编译的 mpsc Receiver 所有权错误已修正，
未放宽警告门禁。旧隔离 PAKE 完整 83 项通过、0 失败、2 项原有忽略，
专项严格 Clippy、根/独立库/专项 Rustfmt、Rust 1.91 独立库 Rustfmt、
155 文件代码规模门禁（600/120）、5 项门禁自测、4 个邀请样本及 1 个指纹向量通过。
独立正常依赖图无 test-utils；根发行清单仍含共享生命周期，不含独立适配器。
根生产源码、三套 Cargo.toml/Cargo.lock、现有直接 Ticket 路径均未修改。
未重跑当前完整根工作区；当前准确 head 的完整 GitHub 常规 CI 为验收门禁。
新 TCP 路径为 Sprite 本地 loopback 实测，尚无新路径的 Windows/macOS 或跨设备实测，
不得以旧 fixture 的跨进程证据替代新路径原生 CI。

最终日志 SHA-256：

- 独立库测试：1faccbbb73a3b5f5786b1c1c11468590571da7710284084f832d34311b46f6c7
- 独立库 Clippy：13ab2e315dee00c9f5ef0f125f141ebde6cb9d533cf8543b510798db23d7c0c7
- Rust 1.91.0 独立库测试：d03983e5c19cc0db820d85d4ee81bfa1a2fc51c013ac26f77f5f1b02d71c780f
- Rust 1.91.0 独立库 Clippy：f26748c2f7b6cb8115a596fca0a9b0d1898e1915070535c1a170c9a075c0d85f
- 完整 PAKE：825e355240a42a9edd8da88e1d9ed27c0325219e54f1850d31c88f242c60d8d2
- PAKE Clippy：a6524938f5aae4c379be86ab1cf93f8cea72f54949111b998cc74ece07371387

复验命令：

    cargo test --locked --manifest-path adapters/invitation/Cargo.toml --all-targets
    cargo +1.91.0 test --locked --manifest-path adapters/invitation/Cargo.toml --all-targets
    cargo clippy --locked --manifest-path adapters/invitation/Cargo.toml --all-targets -- -D warnings
    cargo test --locked --manifest-path tests/pake-prototype/Cargo.toml --test exchange
    cargo clippy --locked --manifest-path tests/pake-prototype/Cargo.toml --all-targets -- -D warnings

准确 head 全部普通 CI、扩展原生 PAKE CI 与普通审查通过后才合并。
不创建 Tag，不发布 Release，不将本切片当作完整 v0.14.0 发行验收。
