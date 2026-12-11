# R13.1-DualPath：隔离双链路路由切换验收

状态：已验收并合并，实际主线独立 CI 全部通过。

基线为已验收 main f38f05d9dfea4ff1f04d117acb3f0f5b8e914183，
Git Tree 5de249bb15bf3a298a6e6f92321bd0634b00e367。
S14.1 合并后常规 CI 48695925041 20/20、PAKE CI 48695924935 4/4。
历史 Windows 撤销 Ticket 总调用超时未复现，但根因仍未确定。

## 1. 研究边界

已有 relay-only、发送方重启、接收进程重启、精确缺失 GET、单链路
netem 延迟/丢包/断网恢复及独立控制 TCP 证据不重复实现。
新增一项 make-before-break 路由切换实验，复用生产邀请 CLI 与现有
NetPair、Terminal、ControlLink、真实恢复缓存及 signed Receipt 验收。
它证明同一主机两个隔离 namespace 中的实际数据路径切换，不等同于
地址迁移、单一 QUIC connection ID 连续性、实体双设备、真实 Wi-Fi/
热点、Windows 网络切换或断电持久性。既有物理外部环境事项保持未执行。

## 2. 拓扑及执行步骤

初始 sender / receiver namespace 仅有 lo 和一对主 veth，分别使用
10.203.0.1/30 与 10.203.0.2/30，双向固定 25 ms netem。两端使用
原生产 --direct、4 MiB+13 字节固定种子 21 载荷、512 KiB/s 上传限额、
120 s TTL 和双方明确 ALLOW。保留同一控制 TCP，使用原 Ticket；
采用现有非断网场景 10000 ms idle 选项，不修改生产默认值或原
2000 ms 断网签名恢复用例。

真实 FsStore 恢复记录至少含 512 KiB 已验证范围且至少剩余 1 MiB
逻辑数据时，确认两端进程未退出且没有最终输出，再创建一对备用
veth（10.204.0.1/30、10.204.0.2/30）。设置固定 25 ms 双向延迟，
对原对端地址安装 /32 路由，保留原源地址并通过 ip route get 核对
备用下一跳和设备。随后主 veth 双向改为 100% netem loss，不恢复主
链路；读取备用计数基线，扣除路由安装重叠期。整个过程不暂停应用，
不修改协议、Ticket、身份、授权、签名、默认期限或外部网络。

仅在 fresh isolated namespace 中执行；复用现有非 root 应用进程、
有限环境、privilege drop 和生命周期管理。删除专用备用接口后再回收
主接口及 namespace holder。宿主网卡、全局 qdisc、防火墙均不修改。

## 3. 通过条件和证据

- 实际主链路切断前发送方向至少 512 KiB 接口字节，切断后主链路
  两方向转发字节均为零；备用链路切断后增量发送方向至少 256 KiB，
  两方向包数非零。接口统计可能包含协议、重传及辅助流量，不是
  精确 payload、丢包率或 BLAKE3 范围统计。
- 两端原进程成功退出，Core 只有一次 Started、一次 Completed，
  无 idle timeout；原 signed Receipt 成功，切换后原控制 TCP
  仅增加 receiver→sender 73 字节，sender→receiver 0 字节。
  不把发生额外 Core attempt 的结果判为本切片通过。
- 最终文件与确定性源内容逐字节相等，输出目录只有目标文件，
  成功后持久缓存 entry 和 sender 临时目录清理。打印源内容 SHA-256、
  已验证字节、主/备用计数、控制增量、切换开始至两端结算耗时。
  SHA-256 是独立内容摘要，不替代生产 BLAKE3/TM1 证明或宣称独立
  BLAKE3 测量；缓存记录仅用于调度，不作为恢复授权。
- 保留原两个真实数据链路场景，Linux GNU stable 同一现有 CI
  步骤使用当前 head 实际 Cargo 构建的 CLI。权限、路由、进度、
  内容或资源断言不满足即失败，不降低现有测试门禁。

## 4. 本地拓扑证据与复验

Sprite Linux x86_64、Python 3.13.17：实际 sudo fresh namespace 路径
连续 3/3 通过原 UDP 延迟/断网与独立 TCP 自检以及新的双向 UDP
路由切换自检。原 UDP socket 地址不变，主链路切断后无转发字节；
备用增量计数分别为 sender 308/308/222 字节、receiver 222/222/222
字节，包含链路辅助数据。宿主 namespace 标识及接口集合
lo、spr0 保持不变。这只证明拓扑和计数机制，不是当前 CLI 的
实际文件传输结果。

复跑自检：

    sudo --non-interactive unshare --net --fork --kill-child -- \
      python3 -B "$PWD/adapters/invitation/tests/quic_network.py" \
      --outer-netns "$(readlink /proc/self/ns/net)" --self-test-only

完整生产 CLI 场景（须先成功构建准确候选）：

    cargo build --locked --all-features --bin sendmer
    sudo --non-interactive unshare --net --fork --kill-child -- \
      python3 -B "$PWD/adapters/invitation/tests/quic_network.py" \
      --outer-netns "$(readlink /proc/self/ns/net)" \
      --uid "$(id -u)" --gid "$(id -g)" "$PWD/target/debug/sendmer" invite

本切片不创建新版本、Tag、Release 或 crate 发布。完整 CI 及实际
DATA_PATH_FAILOVER 日志通过、代码审查和合并后主线复验均完成后，
才能将候选标为通过。

## 5. 候选及合并后实际验收（2026-12-11）

[PR #55](https://github.com/bruceblink/sendmer/pull/55) 候选
b13b648f774880ccd226519816225e6be4900fa7 的普通 CI 48708974809
20/20、PAKE CI 48708974843 4/4。Linux GNU stable job
149727191741 实际完成原两个网络场景和新的 DualPath 场景。
DualPath 切换前已验证 1016356 字节，主链路切断后双向转发量为零，
备用发送/反向增量分别为 3343758/52873 字节，原控制增量 (73,0)，
切换开始至两端结算 6191 ms。完整文件、签名及资源断言通过。

Rebase 合并 main 4e945767595e5347fd8662012b8b8abaefeff946，
Sprite 实测 Git Tree 552e0c33e5ced6853b8510806df547cf61fd38ac
与候选一致。[主线常规 CI](https://github.com/bruceblink/sendmer/actions/runs/48719763547)
20/20、[主线 PAKE](https://github.com/bruceblink/sendmer/actions/runs/48719763566) 4/4。
[主线实际网络 job](https://github.com/bruceblink/sendmer/actions/runs/48719763547/job/149763025131)
三个场景再次全部通过。DualPath 切换前已验证 1049123 字节，
主链路切断后双向转发零字节，备用发送/反向增量 3306598/48619 字节，
控制增量 (73,0)，结算 6125 ms。两轮源内容 SHA-256 均为
cae5b4e6ffb4b8ebd64d3ac825e7520b11bc905f2ff3de0655599f2afa4fb5ce。
正式切片验收完成；物理网络切换、真实双设备及断电仍未执行。
