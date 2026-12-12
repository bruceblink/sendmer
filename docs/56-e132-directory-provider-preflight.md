# E13.2-B：目录摘要的实际 provider 请求边界

状态：候选；保持现行 E13.2-B 为唯一执行切片。基线
9cdb16c8fc6d94001b8f3cce7a2cb6b40d8cce5f，
Git Tree 3ef8e2a766f9c4aa389b00e2761fc69fd7f399e6。
不变更目录摘要 99 字节契约、Core 生产实现、PAKE、默认重试、
权限、依赖、版本或发布。计划见 [06](plan/06-secure-invitation-extension.md)。

## 1. 当前基线和故障边界

[主线常规 CI](https://github.com/bruceblink/sendmer/actions/runs/48933492078)
首次 19/20，Windows MSVC stable job
[150501177806](https://github.com/bruceblink/sendmer/actions/runs/48933492078/job/150501177806)
在原单文件双方 opt-in 签名恢复场景的 sender.expect(CONFIRM)
失败：native terminal prompt unavailable。无法仅从该日志确定
接收端提前退出、输入未送达或控制连接未推进。按原提交复跑一次，
[实际 job 150514138236](https://github.com/bruceblink/sendmer/actions/runs/48933492078/job/150514138236)
全部原生交互场景（含双方恢复）和版本 smoke 通过，常规 20/20；
[PAKE](https://github.com/bruceblink/sendmer/actions/runs/48933492010) 4/4。
历史故障仍需保留，不宣称根因修复。该复验还实际通过现有目录
摘要不一致、完整缓存再验证、路径重叠拒绝、真实目录和空目录交付测试。

增加 terminal_diagnostics.py：原 sender/receiver 等待确认失败时，
仅作一次非阻塞读取和进程状态观测，记录固定提示是否出现、观察字节
数、EOF/overflow/transport 状态；不打印任何原始终端文本、口令、
指纹、Ticket、地址、参数或错误链。提示未观察到不证明未发生。
保留原等待期限、授权、内容及模式恢复断言；重新抛出原失败。
纯 Python 脱敏自测同时进入现有 native console smoke。
这不是生产交互修复，不扩大或绕过确认。

## 2. Provider 证据模型

现有 E13.2-B 校验通过接收端事件证明不进入 Transferring/Exporting，
但事件本身不能证明真实网络 GET 序列。本切片复用同一真实 iroh
MemStore、Collection 与目录接收入口，使用 test-only
EventMask get=Intercept。在 provider 允许每个实际 GET 前记录
其请求；对观察到的全部请求均正常应答，不能靠 fixture 阻断
意外 GET 制造通过。新测试显式使用一次 metadata/data attempt，
仅限新测试的确定性顺序验收；不修改默认重试及其他测试。

固定合成文件 65549 字节；实际目录中一项文件。独立取得
Collection 元数据 hash 与 TM1 清单 hash。允许的 preflight 前缀：
(1) 根 hash seq + verified_child_sizes；(2) 完整 Collection 元数据；
(3) 完整 TM1 清单。锁定 iroh-blobs 的长度验证会获取子 Blob 末块；
本测试证明没有超出允许的 metadata GET，不能解释为预检前网络
传输了零文件内容字节。末块探测的实际流量和物理吞吐不在此测量。

## 3. 必须执行的正负向场景

| 场景 | 预期 GET 数 | 预期行为 |
| --- | ---: | --- |
| Ticket 与批准根 hash 不同 | 0 | RemoteRejected/Metadata |
| 批准文件数不足 | 1 | 根序列长度探测后拒绝 |
| 批准清单长度不一致 | 2 | 不请求完整清单 |
| 批准清单 SHA-256 不一致 | 3 | 完成清单预检后拒绝 |
| 清单声明与实际子 Blob 大小不一致 | 3 | 实际 payload mapping 拒绝 |
| 正确批准摘要 | 4 | 三项预检后实际完整目录下载 |

所有负向同时保留 RemoteRejected/Metadata/nonretryable、单终态、
无 Transferring/Exporting 与空输出断言。正向要求实际 GET 精确等于
独立空 Store 的缺失请求并覆盖四个 fixture Blob，真实输出逐字节
等于源，provider 正常关闭。输出固定 phase/count 和通过标记，
不打印原始 hash 或 Ticket。两个独立 test 函数，不修改任何
生产授权路径或合成通过计数。

## 4. 验收与复跑

    cargo test --locked --all-features --lib core::receiver::tests::directory::wire:: -- --nocapture
    python3 -B adapters/invitation/tests/terminal_diagnostics.py

Sprite 本地完成 Python 脱敏自测、语法、Rustfmt 和代码规模检查。
根完整 Cargo 构建在限时探测内未取得最终运行结果，须以实际后续
编译/测试为准。普通 CI 20/20、PAKE 4/4、实际两项 wire 测试、
既有目录交付/缓存/安全邀请和原生控制台门禁均必须通过。
保留现有全部矩阵和触发范围。准确候选及合并后独立 main 通过后
记录真实 GET 证据并决定 B 退出；不提前发布或进入 E13.2-C。
