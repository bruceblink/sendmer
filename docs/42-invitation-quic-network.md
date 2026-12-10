# E13.1-A9.3b v0.14.0 生产邀请独立 QUIC 数据链路弱网验收

状态：新增真实网络故障候选，待最新准确 head 完整 CI。
A9.3a 的 PR #45 准确 head 1edc615c3a988d0cdcd747f949ff481e72b0365c
已通过普通 CI 48480854848 20/20、PAKE CI 48480854955 4/4。
Linux GNU stable job 148927806319、Linux ARM64 stable job 148927806591、
macOS ARM64 stable job 148927806630 明确通过控制 TCP 回执延迟及断连。
Rebase 合并 main 2b1e5c455d8803d6c867c90363a3cd076e991c28，
Git Tree 69da5bfd9a62fc4072ff00d104f45c436d60bf0d 完全一致。
本切片从该 main 开始，不改已验收生产代码。

## 1. 独立真实数据链路

Linux netem 可以直接作用于测试专用 veth 数据接口。Sprite 的现有
kernel 支持 veth/netem 和隔离网络命名空间，但缺少所尝试的
flower/u32/basic classifier。为避免对共享 lo 施加 UDP 分类规则，
采用两个独立 network namespace，各自仅有 lo 和一个专用 veth，
通过 10.203.0.0/30 测试地址直接互联；不接入主机网卡、默认路由、
外网或实际 relay。IPv6 link-local 也只能经过同一专用 veth。
不修改生产 bind 选项、原加密 Ticket、Offer、签名、地址摘要或协议帧，
不通过重写 Ticket 诱导 QUIC 走测试代理。
测试 CLI 两端使用 --direct，实际跨 namespace 数据必须经过 veth。
发送端控制监听和接收端控制代理监听分别位于各自 lo 的同一数值端口；
Python 调度线程通过 setns 创建真实 receiver TCP listener，再恢复
sender namespace 创建后端 TCP socket。复用已验收 ControlLink，
其转发线程不通过 veth。真实 TCP 控制流与故障数据平面物理路径分离。

测试调度由隔离 namespace 内的特权进程完成，生产应用子进程经
setpriv 使用调用者非 root UID/GID、清除附加组和 capability bounding
set、no-new-privs、父进程死亡信号及有限本地环境。
不传入 runner 凭证、不读取用户文件。调用入口检查不处于传入的
主机 namespace，且初始仅有 lo；不满足则拒绝执行。
专用 veth、receiver namespace holder、socket、线程和子进程均由
测试生命周期管理。正常退出删除测试接口及回收 holder，
外层 unshare 退出释放 namespace。未安装主机 qdisc 或全局防火墙规则。
本测试只需要 Python 3.12+（os.setns）和 Linux iproute2、util-linux，
不增加 Cargo 或 Python 第三方依赖。

## 2. 实际验收场景与证据边界

独立 UDP/TCP 自检使用真实 UDP 数据报：
25 ms 固定 netem 延迟、100% 数据丢弃、恢复；要求实际 UDP 延迟、
实际 drop counter、恢复后的数据报与同时仍可双向通信的真实 TCP。
在修改网络前检查 fresh namespace，结束后回收私有接口。

当前正式 CLI 两场景：
- 延迟及丢包：两个 veth egress 各施加 25 ms 固定延迟及 5% 随机
  kernel netem loss；发送 4 MiB+13 确定性合成数据、原 512 KiB/s
  上传限额、原 120 s TTL、双方明确 ALLOW 与恢复 opt-in。
  要求真实双向 packet counters、发送方向实际跨接口字节不少于文件大小、
  实际 drops 非零（不将配置的概率当成观测值）。
  不以概率丢包宣称精确 QUIC payload 丢失数；计数可能含链路辅助流量。
  接收仅一次 Started/Completed、无 idle timeout、原签名 Receipt 成功，
  实际文件内容一致、完成缓存及发送临时目录清理。
- 短时断网恢复：初始两个方向固定延迟 25 ms，等待原实际持久缓存
  checkpoint 的部分进度（仅调度依据），至少 512 KiB 已验证且仍有
  1 MiB 待传。对两专用 veth 施加 100% loss 持续 4 秒，再恢复 25 ms
  延迟；原 receiver idle watchdog 为 2000 ms，不暂停任一应用进程。
  各阶段重建 qdisc，保留独立 packet/byte/drop 计数；重配置的短间隔
  不计入故障阶段。要求断网实际 drop 非零、未导出、原 sender 仍运行；
  真实第一次 Timeout、第二次 Started/Completed、原签名回执及
  输出字节一致、缓存/发送资源清理。原控制 TCP 不经过故障接口。
  两次实际 Core 的恢复资格和签名验证仍由原生产逻辑决定，
  不修改 Ticket 或伪造 Core outcome。前后实际接口流量证明使用了
  专用链路，但不以接口字节统计替代原 provider 的精确 missing GET。
  旧 A7.2-A7.6 已有实际缺失范围及 Worker 结算证据保持有效。

本轮选择仅在常规 CI Linux GNU x86_64 stable 的现有 test job 新增
5 分钟有界步骤，使用前面 Cargo test 构建的当前根 sendmer，
不使用历史二进制选项。其他原平台矩阵及独立 PAKE CI 保持完整。
该专项要求真实权限和内核 netem；不可用则失败，不静默 skip。
Linux ARM64、macOS、Windows 对应的独立数据故障证据仍未完成。
回环隔离网络不等同于真实跨设备或广域网络测量。

## 3. 实际本地证据与待验收项

Sprite Linux x86_64 实际 unshare/setns/veth/netem 自检通过；
包括普通用户映射 namespace 和 sudo 隔离 namespace 路径。
最后一次以非 root UID/GID 运行保留的历史 A6 二进制，
在真实双向 25 ms/5% loss 的 veth 上实际完成 PAKE、明确批准、
4 MiB+13 文件传输、签名回执及两个进程成功退出。
最终实际 qdisc 统计：
sender 3034 packets / 4466928 bytes / 162 drops；
receiver 1646 packets / 165682 bytes / 75 drops。
文件内容一致，发送临时目录为空，外层接口仍只有原 lo 与 spr0。
这是实际网络拓扑与历史生产 CLI 兼容性证据，不是新 head 的签名恢复
验收；旧二进制不含当前恢复参数，不能代替新增当前 CLI 场景。
本地 Python AST、Rustfmt、180 文件规模门禁（600/120）、
5 项门禁自测、4 个协议样本及指纹向量、Git diff --check 通过。
本地 actionlint 未安装；工作流 lint 由最新 CI 完整执行。
既有 Sprite 依赖存储 I/O 限制仍在，本轮未重新构建最新正式二进制；
当前两个独立 QUIC 场景须经准确 head 的完整普通/PAKE CI 及审查。

复验入口（Linux，必须使用 fresh isolated namespace，实际运行用户非 root）：

    sudo --non-interactive unshare --net --fork --kill-child -- \
      python3 -B "$PWD/adapters/invitation/tests/quic_network.py" \
      --outer-netns "$(readlink /proc/self/ns/net)" \
      --uid "$(id -u)" --gid "$(id -g)" "$PWD/target/debug/sendmer" invite

只运行实际 namespace/UDP/TCP 自检：

    unshare -Urn -- python3 -B adapters/invitation/tests/quic_network.py \
      --outer-netns "$(readlink /proc/self/ns/net)" --self-test-only

未改生产代码、依赖、锁文件、协议及版本。下一步完成本切片真实
运行验收，再继续生产剩余安全审查、Windows 原生终端交互及跨平台
发行演练。不提前冻结协议、创建 Tag 或 Release。
