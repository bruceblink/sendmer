# E13.1-A9.1 v0.14.0 生产邀请安全边界审查与恢复目录隔离

状态：普通设计及代码审查切片，待最新准确 head CI；不是独立密码学审计，
不是协议冻结或正式发行验收。基线为已合并 PR #42 的 main
e98f2025589b4b62db464f8964bd8171f7932b5b，Git Tree
f0a67dfbddfe2f625b38cdb9bcbcc541e52acbf9。
PR #42 验收 head 939b4bc6dbc54da5c3faf5a0bd01f12e62e3d8dd，
常规 CI 48472446673 20/20、PAKE CI 48472446652 4/4 成功。
Linux x86_64 job 148899774900、Linux ARM64 job 148899775092、
macOS ARM64 job 148899774955 真实 CLI 恢复允许及拒绝均通过；
独立候选 Linux/macOS job 148899773836、148899774275 亦通过。
Rebase 后完整 Git Tree 一致。新切片不替代这些历史证据。

## 1. 当前威胁模型与参数核对

目标是手工定位地址、独立可信完整 pin、六词口令、双方明确同意后的
一次性单普通文件交付和最多一次显式签名恢复。网络对手可篡改、重放、
中止或拖延控制帧；对端身份认证不等于本地批准或授权真实 Core 结果。
本次不把自行报告的指纹、进度、文件名、缓存摘要或 signed request
解释为远端真实传输成功、失败或持久恢复资格。

当前源码参数：
- 固定 EFF 7776 词表、六个独立无偏选择，固定 SHA-256 与 normalization profile。
  均匀随机生成约有 77.55 bit 理论选择空间；不是人工选择口令的实测熵。
- 现有 Pakery SPAKE2 P-256；Argon2id v0x13、64 MiB、t=3、p=1，
  64 字节 KSF 输出后调用库的 scalar reduction。源码使用 OS fallible entropy，
  不自定义曲线运算。现有 identity proof 使用 Ed25519 严格验证。
- 已验证 PAKE 后分别派生 summary/Ticket AES-128-GCM 单次密钥。
  Context 含身份、邀请/尝试 ID、到期时间及完整 offer digest。
  原 summary 固定 50 字节；Ticket 明文上限 4096 字节；固定控制帧头 9 字节，
  大小在读取正文前验证。一次 Grant 及 Receipt 仍为原固定签名格式。
- TCP connect 5 秒、认证阶段最多 30 秒、邀请 TTL 1..1800 秒（CLI）；
  绝对单调 deadline 不续期；每服务 4 connection、2 KSF（128 MiB
  参数预算，不是 RSS 上限）、1 share。Registry 默认 64 invitation、
  4 admission worker、每 60 秒全局 20 次 start；每邀请滚动窗口 5 次、
  累计认证失败 20 次后撤销。实际任务仍持有资源直到结束。
- 本地恢复明确 opt-in，接收端必须有持久 cache、限定 idle watchdog 和
  单次 data attempt；严格 Core 失败、实际 store reopen 和同一原 Ticket
  的一次签名许可共同约束第二次调用。已完成导出不因回执失败被回滚。

以上为固定源码和已有候选测试证据，不是第三方库独立密码学验证、全局
DoS 防护或跨进程 RSS/CPU 上限。手工完整 pin 必须来自可信渠道；
单个接收者可在拥有 bearer Ticket 后绕过自愿控制路径，撤销不能召回
已交付凭据。持久 cache 不是加密保险库。进程本地限额不限制多个进程总量。
真实跨设备/弱网压力、Windows 原生控制台和发行资产验证继续开放。

## 2. 审查发现：输出与缓存目录重叠

原 A8 只检查输出/缓存为绝对路径，未检查两者是否重叠。
ReceiveCacheLease::remove 在成功路径递归删除已完成的内容地址条目；
若用户选择缓存条目内部作为输出目录，最终文件可能被同一缓存清理移除。
同一目录、嵌套目录及已有 symlink 祖先别名都可能使字面不同的路径重叠。
这是对实际代码路径的审查发现，不是已复现的用户数据丢失事件；
本轮不执行会删除用户数据的验证。

修复：
1. 新增 std-only RecoveryPaths，读取现有祖先的真实 canonical 路径，
   不创建缺失目录，并追加缺失正常路径组件。拒绝相对路径、ParentDir、
   已存在非目录、无法解析的别名及任何方向的重叠。
   Windows/macOS 对路径组件按保守大小写折叠比较，Windows 缺失组件拒绝
   尾部点/空格；不以字符串前缀混淆 cache 与 cache-other。
2. CLI 的原恢复参数 preflight 调用同一只读 Core 检查，发生错误时仍
   退出 2，不到达口令提示，不创建缓存、输出或连接。
3. 第一 checked Core 调用前独立验证；在产生 evidence 前重新检查解析的
   两个目录是否与初始一致。不可 Clone 的 evidence 保留原解析路径，
   消费前再次校验，不仅比较原 Ticket digest。既有实际 verified ranges
   三重检查和签名许可保持不变。
4. 实际 checked TM1 导出前，使用已取得 cache lease 的 canonical 根目录
   再校验输出隔离。非重试 Filesystem/Exporting 错误禁止导出。
   原直接 Ticket/目录（不带批准文件 expectation）路径不新增限制。

这是一项保守的用户本地目录策略。双方目录须由用户控制，且在整个传输
期间保持稳定。它不保证阻止恶意本地进程的并发目录替换、挂载变化、
所有文件系统专有别名或 race；不声称路径检查提供原子安全沙箱。
大小写折叠策略可能在大小写敏感卷上保守拒绝本可共存的名称。

## 3. 验收与证据

Sprite Linux x86_64：Rust 1.91.0 与 1.99.1 实际独立路径模块各 3/3；
参数解析各 5/5；独立路径模块 Clippy all/nursery -D warnings 通过。
覆盖缺失目录无副作用、同名/嵌套/近似前缀、普通文件、Unix symlink
祖先重叠及别名目标变化；Windows/macOS 大小写用例交由平台 CI。
新增 Core 测试用真实 partial cache 和有效 fixture Ticket：
拒绝缓存条目内部输出且不改动 manifest、不创建输出、不产生 evidence；
Unix 输出别名被改指后拒绝原 evidence。另直接检查导出错误分类。
根正式 CLI 和独立候选的共享 PTY smoke 新增四个重叠目录场景，
包括实际 cache sentinel 保留及无认证/输出目录创建。
原正常、故障恢复、拒绝许可和直接 Ticket 回归必须全部通过。

根/候选/原型 Rustfmt、176 文件规模门禁（600/120）、5 项门禁自测、
4 个协议样本与 1 个指纹向量、Python PTY 语法、Git diff --check 通过。
完整 Cargo Clippy 受 Sprite 共享依赖文件系统 wait_on_buffer I/O 阻塞，
超时退出 124，未取得新增 Core/CLI 完整编译或运行结果。
需要最新准确 head 的完整普通与 PAKE CI、代码审查后合并。
未修改依赖、锁文件、协议字段、密码参数或发行版本。

后续继续审查主动资源压力、协议与安全边界、Windows 原生控制台，
再进行跨平台发行演练和版本收敛；不将当前审查称作完整安全认证。


## 4. 最终 A9.1 验收与合并（2026-12-10）

PR #43 的准确 head ccecec2bad984473370b60cc240c257ece9ec38c
常规 CI 48476615240 20/20、PAKE CI 48476615922 4/4。
Linux GNU stable job 148913626007、macOS ARM64 stable job 148913625727
真实路径别名及重叠/终端回归通过；Windows MSVC stable job 148913625871
目录隔离及大小写变体通过。Rebase 合并 main
d8a51eb8928c2f739081045fa3b651610ce7d999，
Git Tree 81d1a3086115c2715fdca40b1a032e4673cfea3f 一致。
本切片已合并，剩余安全及发行门禁仍开放。
