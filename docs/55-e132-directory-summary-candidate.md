# E13.2-B：目录摘要候选格式

状态：候选设计。本文定义实现前的摘要字段和计算规则。它不改变当前 50 字节单文件
`FileSummary`，也不接入生产邀请交付。普通审查通过后，代码实现必须新增目录专用版本和
负向测试。

## 1. 摘要字段

目录邀请使用独立 `directory_summary_schema = 1`。字段按以下顺序编码：

| 字段 | 编码 | 规则 |
| --- | --- | --- |
| `schema_version` | 1 byte | 固定 `1` |
| `manifest_schema_version` | 1 byte | 固定 `1`，对应 TM1 |
| `root_kind` | 1 byte | 固定 `directory` 值 `2` |
| `entry_count` | u64 big-endian | 包含目录和文件条目 |
| `file_count` | u64 big-endian | 只包含普通文件 |
| `total_size_bytes` | u64 big-endian | 所有普通文件 payload 字节总数 |
| `manifest_bytes` | u64 big-endian | 规范化 TM1 JSON 的字节数 |
| `manifest_digest` | 32 bytes | `SHA-256(canonical_tm1_json)` |
| `payload_root_digest` | 32 bytes | Core 准备结果提供的 payload 根身份 |

摘要总长度为 126 字节。字段不使用可变长度字符串，不携带文件名、路径、Ticket、地址、
短口令、私钥或内容片段。未知版本和长度必须在读取字段前拒绝。

## 2. 计算规则

发送方必须从同一次真实 TM1 准备结果产生摘要。不能重新扫描目录后拼接摘要，也不能从
接收方提供的文件列表计算摘要。

1. TM1 先通过现有路径、条目、entry ID、payload 映射和元数据校验。
2. 条目按照规范化路径编码和稳定 entry ID 排序，然后生成无额外空白的 UTF-8 JSON。
3. `entry_count`、`file_count`、`total_size_bytes`、`manifest_bytes` 和目录深度分别应用
   明确上限。任意累加溢出、重复路径、重复 entry ID 或文件大小不匹配都失败关闭。
4. `manifest_digest` 对最终规范化 JSON 计算 SHA-256。任何字段变化都会改变摘要。
5. `payload_root_digest` 必须来自 Core 实际准备的 TM1 collection 或等价根身份。适配器不能
   使用文件名、目录路径或宿主临时值替代它。

## 3. 授权绑定

PAKE transcript、摘要密文、双方批准签名和一次性授权都绑定完整 126 字节摘要、邀请 ID、
双方临时公钥和邀请期限。发送方在交付 Ticket 前再次比较准备结果和授权摘要。接收方只接受
同一邀请、同一认证会话和同一摘要的授权。

以下任何变化都返回稳定的 `summary_mismatch` 或 `invalid_summary`，不启动 Core：

- TM1 JSON 被替换、截断、重排或加入未知字段。
- 文件数量、总字节数、清单字节数或根类型变化。
- payload root digest 与实际 Core 准备结果不同。
- 授权来自其他邀请、其他认证会话或其他临时身份。

## 4. 资源上限和兼容性

摘要字段本身固定 126 字节。TM1 的清单大小、条目数量、文件数量、总 payload 字节和目录深度
继续由发送选项和 Core 实际限制控制。摘要固定长度不代表目录扫描、清单解析或 payload 发送
可以无限增长。

旧单文件邀请继续使用既有 `FileSummary` 编码。直接 Ticket、Legacy Collection 和显式 TM1
CLI 不读取目录邀请摘要。旧接收方遇到 `directory_summary_schema = 1` 必须返回稳定的不支持
错误，不能降级为单文件授权。

## 5. 实现验收

- 规范化 TM1 生成同一摘要时结果稳定，文件系统枚举顺序不影响结果。
- 任意字段、路径、条目顺序、payload 大小或根 digest 改变都会改变摘要或被拒绝。
- 摘要长度、版本、整数溢出、未知字段和截断输入均在网络副作用前拒绝。
- 真实准备结果、双方批准摘要和最终 Ticket 交付使用同一摘要字节。
- 单文件现有协议和所有 E13.1 回归保持不变。
