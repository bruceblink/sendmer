# A13.1-B：独立 IPv4 UDP multicast 适配器

状态：A13.1-B 已验收并合并，未接入正式 CLI。基线 ffb4ca811bdcebb5b8437d788912ff578b2f5e20，
Git Tree 4da4f06d788e4036a4c19dce58273573c11fb5e4。
PR #58 候选及合并后主线各 20/20，A13.1-A 已验收。

## 1. 实现边界

新增独立、publish=false 的 Rust package adapters/discovery
(sendmer-discovery 0.1.0)，不成为根 crate 的默认 feature、依赖或
公开 API。不修改根 Cargo.toml/Cargo.lock、既有邀请、Core、版本
或正式发布行为。保留已验收七字段 JSON 语义，将原 reference codec
迁移至 shared/discovery/announcement.rs，根 integration test
与独立 package 使用同一文件。增加显式公开字段构造及读取接口，
validated Announcement 仍不实现 Deserialize/Debug；不等于认证。

独立 Cargo.lock 复用根锁定的 serde 1.0.229、serde_json 1.0.151、
socket2 0.6.5 直接版本，独立解析传递依赖。Rust MSRV 1.91。
Linux 提供 transport；其他平台当前仅提供 portable codec，不假定
Windows/macOS multicast socket 行为已验收。后续跨平台 transport
与客户端 UI、权限、实体设备验收按 05/10 单独安排。

## 2. 接口与网络语义

Discovery::open(interface, NonZeroU16 port) 必须由调用方主动调用，
选择已配置的本地非回环单播 IPv4。候选组 239.255.83.77
（管理域组播地址，未主张公开标准/注册），端口由调用方显式指定，
实验使用 53319。不使用 LocalSend 默认组或端口，不做地址扫描、DNS、
HTTP、自动连接、后台 worker 或持久信任库。

发送 socket 绑定明确源 IPv4 与 OS 分配的源端口，设置 IP_MULTICAST_IF，
TTL=1、关闭本机 multicast loop。接收 socket 排他绑定组地址和指定端口，
按同一接口加入组并设置 IP_MULTICAST_ALL=false，拒绝普通单播及其他
组/接口混入。申请 64×2048 字节接收缓冲；实际大小由 Linux 决定，
不是精确内存上限。非阻塞、每次 poll 最多处理一个数据报；2049 字节
接收数组用于在 Linux 截断语义下拒绝所有大于 2048 字节的报文。
来源为实际 UDP 源 IPv4，不信任公告自称地址。丢弃非候选单播地址、
零源端口及同本地 IP 报文；不声称解决多网卡 self/replay 或地址欺骗。
返回 untrusted Candidate，不自动产生可信 pin 或调用传输。

request_refresh 只登记一次显式发送请求；open 和 request 不发送。
poll_send 按单调时钟一次最多发一个、每次请求最多三个、相邻发送
至少一秒（跨 refresh 同样适用），请求间隔至少五秒。不补发迟到
批次；busy/cooldown 明确返回，发送错误或公告过期清除 pending，
不自动重试。cancel_refresh 丢弃剩余，保留 cooldown；owner drop
关闭 socket。无隐式线程或循环任务。调用方应采用有界调度而非忙轮询。

入站按 owner 单调 token bucket 32 datagrams/s、burst 32，拒绝包
同样消耗 credit；无 credit 时不读取或解析，留在有界内核队列，
不能保证内核不丢包。该预算限于单 owner、单接口，不是全系统抗
DoS 或跨 owner 重建限额。多接口统一预算与最多 64 个候选的注册、
单调过期、去重和重放规则属于 C，尚未实现。错误为固定枚举，无原始
报文、标签、完整指纹或底层错误文本日志。应用必须将所有发现输入
视为不可信，独立可信完整指纹和双方批准仍由 E13.1 决定。

## 3. 实际隔离实验及本地证据

复用 existing NetPair 的两私有 Linux namespace 和显式 veth；
增加第二对隔离 veth 作为未选接口。实际 Rust probe 通过 setpriv
降为非 root，清除组、capability bounding set、禁止提权并设置
parent death signal。仅 Python fixture 配置 namespace；不更改
宿主网卡、路由或防火墙。仅用合成公开字段。每个正向场景要求真实
接收端原 UDP 来源与内容字段、精确数目，结束后重新打开原组/端口。

- 正常刷新真实发送/接收 3/3；相邻发送间隔检查，busy/cooldown 生效。
- 发送一次后取消，接收恰好 1 个；后续 poll 无发送。
- 每个场景独立注入畸形 JSON 与 4096 字节合法 JSON 前缀，分别拒绝
  1/1；验证不是截断后误判成功。
- 其他组、单播及未选接口的对照 socket 实际收到了合成报文。
  另在未选接口加入相同组的独立 socket 后向适配器端口发送，
  适配器接收计数仍精确，证明本实验拓扑上的过滤行为。
- 80 个实际畸形报文突发，处理 32 个后实际返回 RateLimited；
  确定性单测独立验证 32 初始额度、31.25 ms 补给及封顶。
- 排他重复打开被拒绝，原 sender/receiver drop 后同端口重新绑定成功，
  清理后宿主 namespace 与接口集合 lo/spr0 不变。

Sprite Linux x86_64、Rust 1.91.0 与 1.99.1 各实际编译独立包，
11/11 单元与契约测试（3+8）通过，1.99.1 严格 Clippy 通过。
加强对照版真实隔离网络在两个工具链各运行一次，两次均通过；
两次突发均在 32 个报文后限流，宿主网络不变。根 crate 打包文件列表
包含共享 codec 和契约测试，格式、201 文件规模门禁及 Actionlint 通过。
这些不是完整根 workspace 的本地编译或物理双设备、Wi-Fi、其他 OS
及自动授权验收。

复跑（仓库根目录，使用本候选源码，不能使用旧二进制）：

    cargo test --locked --manifest-path adapters/discovery/Cargo.toml --all-targets
    cargo build --locked --manifest-path adapters/discovery/Cargo.toml --example multicast_probe
    sudo --non-interactive unshare --net --fork --kill-child -- \
      python3 -B "$PWD/adapters/discovery/tests/isolated_multicast.py" \
      --outer-netns "$(readlink /proc/self/ns/net)" --uid "$(id -u)" --gid "$(id -g)" \
      "$PWD/adapters/discovery/target/debug/examples/multicast_probe"

## 4. 验收门禁

在现有 lint/MSRV/Linux GNU stable 作业增加独立包格式、严格 Clippy、
MSRV 实际测试和真实隔离 multicast；不增加普通 CI 矩阵，不删除或
削弱任何旧门禁。根矩阵执行共享 codec 契约 8 项，独立 package
编译/11 项测试和 Linux 隔离网络必须取得当前候选日志。
PAKE 与资源基准仍按已有触发范围，不重复无关验证。通过完整适用
候选 CI、普通审查、Rebase、代码树核对及独立 main 验收后关闭 B，
进入 C 的候选注册与单调过期。正式 CLI 与发布版本不变。

## 5. 最终验收与 C 衔接

PR #59 候选 30d47ca5da92ea1cd4d446eacf23def4524a00ab 的普通 CI
48755934179 20/20；15 个平台/工具链作业均执行八项根公告契约，
独立包 MSRV 和 Linux stable 各 11/11。实际 Linux stable job
149883256087 组播 3/3、取消 1/1、畸形及超长各拒绝 1/1、三类
对照过滤、32 报文限流及关闭重新打开通过，既有 QUIC 三场景通过。
Rebase main 6b9ea39c01e0c3b43726d5bdf144248efcd3405b，Git Tree
d3dab15e98ac9e3423e19d8cbd1d8ac3dc246885 与候选一致。
[合并后普通 CI 20/20](https://github.com/bruceblink/sendmer/actions/runs/48757960084)，
[实际组播日志](https://github.com/bruceblink/sendmer/actions/runs/48757960084/job/149890173180)
复验独立包 11/11、正常/取消公告、拒绝、接口过滤、限流及关闭成功，
原独立 QUIC 三场景通过。
[最终记录](https://github.com/bruceblink/sendmer/pull/59#issuecomment-7616751774)。
本阶段退出。C 复用已验收组播传输、扩展单 owner 的接口集合和共享
预算，并增加会话内候选注册；见 [53](53-a131-discovery-session-registry.md)。
