# A13.1-A：局域网发现公告参考契约

状态：A13.1-A 已验收并合并；此文保留原参考契约与历史实现边界。执行路线以
[05-local-discovery.md](plan/05-local-discovery.md) 为准。本文件只定义
本切片的参考契约、实现边界和证据。

## 1. 现有契约对齐

沿用 tests/fixtures/invitation_discovery_v1.json 的七个字段，不创建
第二套公告格式。早期 [发现评估](06-local-discovery-adapter-evaluation.md)
示例曾使用 12 字符截短指纹，而既有 fixture 和 E13.1 指纹向量使用
64 个小写十六进制字符。参考契约以原 fixture 的完整字段为准，短指纹
仅在展示层派生。完整公告指纹仍然未认证，不能用它自动构造可信 pin。
独立可信完整指纹、PAKE、双方批准及 Ticket 交付仍由 E13.1 决定。

## 2. 七字段 v1 JSON 对象

| 字段 | 约束 |
| --- | --- |
| schema_version | 整数 1 |
| invitation_id | 规范小写 UUID v4，检查 RFC variant |
| expires_at_ms | 无符号整数，绝对 Unix 毫秒；剩余期限大于零且不超过 1800000 ms |
| sender_label | 显式用户展示标签；非空白，最多 32 Unicode 标量；拒绝控制、行分隔及列出的双向格式控制字符 |
| device_fingerprint | 64 个小写 ASCII 十六进制字符，未认证的候选标签 |
| protocol | 精确字符串 sendmer-invite-v1 |
| control_port | 1–65535 整数，连接时仍需核对真实 Offer |

原始输入最多 2048 字节，在解析之前检查，包含空白和转义字节。
只接受单个 UTF-8 JSON 对象；拒绝位置数组、重复字段、缺字段、未知
字段、类型错误、超界数值和尾部其他 JSON。编码与解码都核对字段
和时间约束，编码输出同样受 2048 字节限制。不定义或接受 Ticket、口令、qr_secret、文件名、内容摘要、私钥或
公告自称的地址字段。合法发布者不得将这些信息放入展示标签。恶意
发送者仍可能把任意短文本伪装成标签；codec 不宣称能识别其语义。
标签为不可信纯文本，不隐式读取主机名、账号或文件信息，不作为
稳定设备标识，不记录原始包/标签/完整指纹或原始 serde 错误。

## 3. 时间、来源与资源边界

参考 codec 显式接收 now_ms，不读取系统时钟。过期等于截止时间时拒绝，
允许的最大剩余期限与已有生产 Offer 30 分钟上限一致。这只是候选的
wall-clock 筛选，不保证发送方在线或授权有效。后续 C 阶段需要将
首次观测的剩余时间映射到本地单调时钟；重复包不得延长期限，重放
不得恢复已过期候选。发送方真实单调截止与 Registry 才是权威。

后续 B/C 的候选预算（尚未实现或实测）：每个显式会话 owner 最多
64 个候选，入站总量 32 datagrams/s、burst 32，所有接口共享总预算，
不依据可伪造的源地址分配无界状态；每次用户启动/刷新最多三次
公告，相邻至少 1 秒、用户刷新间隔至少 5 秒。实际 UDP 接收缓冲
需要足以识别超长包（2049 字节或显式截断状态），不得先截断再解析。
这些数值进入 B/C 前复核并通过饱和、取消和清理测试；没有网络运行
结果前不宣称已具备限流或抗拒绝服务能力。

地址由实际数据报来源和所选本地接口确定候选，未认证的公告不触发
主动连接、DNS、HTTP、PAKE 或 Core。端点授权、地址范围及权限拒绝
在 B/D/E 按实际平台和控制边界验收。只保留会话内有界候选；手工地址、
独立可信指纹及原 Ticket 入口仍可用。

## 4. 实现与验收范围

tests/support/discovery_contract.rs 为 test-only reference codec。
tests/discovery_contract.rs 复用原 fixture，覆盖往返、原始字节上限、
非法 JSON、数组/尾部数据、缺失/重复/未知/敏感字段、错误类型、
UUID/指纹、Unicode 标签、端口、显式时间和过期边界。
已校验 Announcement 不实现 Deserialize 或 Debug；私有 wire 类型只在受控解码入口使用，避免无验证反序列化及误日志。错误枚举只有固定类别，不携带原始消息。无生产依赖、Core、密码协议、
Cargo feature、锁文件或版本变更。尚未实现 socket、注册表、HTTP、
自动发现、可信 pin 构造、平台权限或真实设备 UI。

本地使用原源文件和原 fixture，复制到隔离临时 Cargo probe，仅使用
根锁文件中相同版本的 serde/serde_json（传递依赖单独离线解析），
Rust 1.99.1 与 1.91.0 各实际 7/7 测试通过，1.99.1 严格 Clippy 通过。此证据不替代完整
sendmer 编译或跨平台 CI。04 已完成独立验收；本候选合并前要求实际相关测试、完整普通及
适用 PAKE 门禁、代码审查及合并后复验。候选预算待 B/C 真实
执行验证。本切片仅修改测试与文档，不增加 PAKE 或资源基准工作流
的触发范围。

## 5. 最终验收与下一阶段衔接

PR #58 候选 c014ab3bea452b8fe9e3f6c66ef98afe959131a4 的常规 CI
48750853362 20/20；合并 main ffb4ca811bdcebb5b8437d788912ff578b2f5e20，
Git Tree 4da4f06d788e4036a4c19dce58273573c11fb5e4 与候选一致，
合并后常规 CI 48753129530 20/20。两个矩阵各 15 个实际
discovery_contract 测试作业均为 7/7，原专项门禁保持通过。
[最终记录](https://github.com/bruceblink/sendmer/pull/58#issuecomment-7616109041)。
A13.1-A 工程验收结束。B 将原 test-only codec 迁移为
shared/discovery/announcement.rs，原测试复用同一源文件，新增显式
公共字段构造器及真实 Linux transport；具体适配范围见
[52](52-a131-ipv4-multicast-adapter.md)。不重复定义 wire 契约。
