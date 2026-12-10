# E13.1-A9.3a v0.14.0 生产邀请独立控制 TCP 弱网与断连

状态：A9.3 的独立控制平面测试切片，待准确 head 完整 CI。
本切片延续 PR #44 的实际资源压力验收。准确 head
e062189a9c66d2ac0a5d2832696b7f89c3bd18f4 的常规 CI
48479352008 20/20、PAKE CI 48479352024 4/4 全部成功。
Rebase 合并 main 9a45dde88eb032d38a2e8d0cfbfaa5a2e969a4a4，
Git Tree e239945843bd244852651df2560691091ac4135a 完全一致。
本切片已同步至合并后的 main 基线。
不将本地夹具通过解释为最新正式 CLI 的运行验收。

## 1. 既有弱网证据与边界

已有 A7.2-A7.6 的实际 provider throttle、原 signed grant、两个
checked Core、真实 Worker 暂停/恢复、定向撤销、缺失范围及 join 证据；
A8.1 的生产 CLI POSIX 双进程暂停/恢复和许可拒绝已验收并合并。
但暂停整个发送进程同时暂停控制 TCP 与 QUIC，不能证明两者独立故障。
现有 tests/support/weak_network.rs 的 UDP 转发、限速、丢包、延迟、
抖动与断网 fixture 仅适用于原直接 Ticket 的 opt-in macOS 测试，
其测试 Ticket 地址重写不能直接用作新邀请加密 Ticket 的生产验证。
本切片不修改该既有 fixture，也不称其为新邀请的实际丢包证据。

## 2. 独立控制链路 fixture

新增标准库 Python ControlLink：IPv4 loopback 监听、同一数值端口连接
IPv6 loopback 的真实 sender。接收方仍使用原完整可信 pin 和六词，
原 Offer 的 port 字段、签名、摘要、加密 Envelope 和原 QUIC Ticket
不经解析、替换或重新加密；仅 TCP 控制流经过 fixture。
真实应用进程与数据平面不受测试暂停信号影响，relay 明确禁用。
每次读取最多 512 字节，最多 7 字节一次写入，写入前固定 4 ms 延迟，
每方向最多转发 16384 字节。TCP 可能在内核合并实际分段；验收只声明
真实字节透明的小块写入和延迟，不声明固定 TCP packet 边界。
fixture 可暂停 receiver→sender 转发，实际观测暂停确认；
关闭仅 fixture 两个真实 socket，发送 TCP EOF，不关闭应用进程。
无额外第三方依赖、外网连接、测试专用生产开关或日志秘密。

## 3. 两个真实 CLI 场景

复用现有根 sendmer invite 和独立候选共享的 POSIX 双终端 smoke；
实际 4 MiB+13 字节文件、512 KiB/s 原上传上限、120 s 原邀请 TTL、
10 s 接收 idle watchdog，双方明确选择恢复及真实 ALLOW。
等待实际持久缓存 advisory checkpoint：已验证至少 512 KiB 且剩余
至少 1 MiB，未完成并无导出文件。该 checkpoint 仅用于故障调度及
保留摘要核对，不参与签名许可、实际 store 或缺失范围授权。

- 延迟签名回执：暂停 TCP 的 receiver→sender 方向，实际 QUIC
  继续传输。接收端仅有一次 Started/Completed，无 idle timeout，
  实际文件完整、完成缓存条目删除、退出 0。发送方仍在等待，
  不能提前输出已验证签名回执。释放转发后观察真实额外控制字节，
  发送端验证原回执、退出 0，实际发送临时目录清空。
- 控制 TCP 中断：实际文件处于部分接收时关闭 fixture 两侧 socket。
  发送、接收进程均自然失败退出 4；接收仅一次 Started，实际
  Cancelled 或 Failed，不允许 idle timeout 作为断连验收证据，
  无 Completed/成功回执/最终文件；保留相同第一次会话的部分缓存，
  且发送临时目录清空。无二次 Core、无 SIGSTOP/SIGINT 或
  注入合成结果。两端真实业务代码必须有序结算。

两场景核对双方真实终端恢复、不回显短口令、控制双向小块写入。
成功场景证明本地 receipt send 与远端 receipt verify 的独立性；
断连场景只证明实际已观察 EOF 后的取消与保留语义，
不声称所有 TCP 黑洞可立即检测，亦不声称 QUIC bearer Ticket 可召回。

## 4. 本轮已取得的证据

Sprite Linux x86_64：ControlLink stdlib 实际 TCP 自检连续 5/5，
覆盖双向字节一致、小块延迟、暂停不向后端转发、释放后实际到达、
双方 EOF 与线程 join；自检也接入既有 native PTY smoke 的起始位置。
额外使用 Sprite 上历史 A6 二进制完成一次实际 IPv6 sender、
IPv4 proxy/receiver、真实 PAKE、双方明确 ALLOW、文件完整和双方退出 0。
该历史二进制不含当前 CLI 恢复选项，仅验证夹具兼容性，
不属于当前 head 的两个新增场景运行证据。
Python AST、178 文件规模门禁、5 项门禁自测、协议样本及 Git diff 检查通过。
本轮仅测试/文档改动，没有修改 Rust 生产代码或 Cargo 锁文件；
最新完整 CLI 二进制未在本地重新构建（既有 Sprite Cargo 存储 I/O 阻塞）。
新增两场景依赖最新准确 head 的常规与 PAKE CI 实际运行，
不能用旧二进制或独立自检代替。

    python3 -B adapters/invitation/tests/control_link.py
    python3 -B adapters/invitation/tests/cli_pty.py target/debug/sendmer invite

## 5. 剩余边界

A9.3b 继续独立数据 QUIC 的可控延迟、丢包与断网验收。
需要可靠隔离 iroh 替代直连路径，保持原生产加密 Ticket 不变；
不能靠直接 Ticket 重写或暂停整个进程冒充独立数据故障。
Windows 原生控制台、真实跨设备/跨网络弱网和发行演练仍开放。
本切片不冻结协议、不改版本、不创建 Tag 或 Release。


## 6. 最终 A9.3a 验收与合并（2026-12-10）

PR #45 准确 head 1edc615c3a988d0cdcd747f949ff481e72b0365c
常规 CI 48480854848 20/20、PAKE CI 48480854955 4/4 全部通过。
Linux GNU stable job 148927806319、Linux ARM64 stable job 148927806591、
macOS ARM64 stable job 148927806630 实际控制 TCP 延迟/断连均通过。
Rebase 合并 main 2b1e5c455d8803d6c867c90363a3cd076e991c28，
Git Tree 69da5bfd9a62fc4072ff00d104f45c436d60bf0d 完全一致。
继续独立 QUIC 弱网切片；不提前发布。
