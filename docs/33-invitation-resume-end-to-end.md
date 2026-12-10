# E13.1-A7.3 v0.14.0 签名恢复端到端与撤销竞争候选

状态：实际协议与 Core 的端到端测试切片，待最新 CI 验收。
基线：PR #41 的 A7.2 head 04ad4f441039ba907ec0eccb57d476567d533986，
以及独立 lint 修复 b213fe7ece7aa69a32b72d108f7b5593a5bec280。

## 1. A7.2 CI 修复

原普通 CI 48438449292 为 19/20；唯一失败 job 148783412757
是 Rust 1.100 Clippy significant_drop_tightening。
两个真实恢复测试 MutexGuard 在最后断言后显式 drop。
不修改生产行为、断言、超时、Rust 版本或 lint 规则。
修复前准确 head 的 15 个跨平台测试 job、Rust 1.91 API contract、
check-deps、workflow-lint 与 installer-test 均成功。
Linux GNU stable job 148783412822 明确通过新增五项 Core 恢复回归、
opt-in 首次成功的独立接收及原实际 missing-range 证据测试。
原 PAKE CI 48438449336 成功。
该证据只属于修复前 head；修复后的准确 head 仍需最新 CI。

## 2. 端到端测试边界

新增根二进制 test-only fixture。子进程使用真实 ControlOwner、
PAKE、双方批准、receive_file_with_resume、实际持久 FsStore、
第一 checked Core、原签名 Request/Grant、第二 checked Core 和 Receipt。
父进程使用真实 iroh-blobs provider、实际 TM1 单文件、原认证控制连接、
原 accepted Registry 和原加密 Ticket。
测试 provider 用真实 throttle 事件暂停第一 data GET；
不注入合成 Core 返回值、不更改生产重试策略或超时。
首次超时必须实际产生 Failed/Timeout/Transferring/retryable，
且缓存实际已验证逻辑字节不少于 512 KiB。
第一失败后用受信任的本地测试观察屏障独立重开 FsStore，
保存实际 missing GetRequest，再释放接收端。
生产恢复资格仍由 A7.2 的独立三重实际缓存证据决定，
文件标记仅控制 fixture 时序，不作为协议或恢复授权输入。

复用生产 sender 的 exchange_delivery：
原生产 PreparedReservation 仍只使用其真实 Worker.issue_ticket，
验证实际 live 状态、原摘要、原 Registry 与签名。
成功验证回执后保留原 Wire 直至 Worker.finish_success 实际结算；
失败仍关闭并 join 原 Worker。
测试独立 provider 的专用入口仅在 cfg(test) 下编译，
不进入正式 CLI/库，不接受生产任意 Ticket 或故障注入参数。
本 fixture 不经过生产 PreparedSender 文件导入/限速 Worker，
因此不能代替生产 Worker 的实际弱网故障注入、资源租约和 shutdown 验收。

## 3. 四项回归门禁

- 正常恢复：第一实际超时，无已导出文件；第二 data GET 必须与
  第一真实重开的 missing GetRequest 完全一致；最终文件字节一致、
  两个不同 Core session、成功 Receipt、缓存清理与 Registry Used。
- Grant 前撤销：实际第一 Core 失败及缓存重开之后、释放观察屏障前，
  父进程撤销 publication、等待原控制发送操作和 provider shutdown，
  不允许第二 data GET、第二 Core 终态或输出；实际缓存仍可重开、
  Registry 保持 Revoked。
- 第二次实际运行期间撤销：第二 data GET 已到达真实 provider，
  其 throttle 预算达到 1 MiB 时暂停；尚无第二终态即撤销，
  等待控制操作、provider shutdown 与真实接收结果。
  允许 Cancelled 或实际连接/传输中断的可重试 Failed；
  不以第二次 idle Timeout 充当撤销证据。
  保留部分缓存，不导出、不签成功回执，Registry 保持 Revoked。
  第二 GET 仍须与真实 missing 完全匹配。
- 导出后回执前撤销：第二真实 Core 已返回 Completed 事件，
  在发回执前本地屏障暂停，撤销并等待发送控制和 provider shutdown。
  保留已提交的实际文件、已清理的缓存及 Completed，不伪造 Cancelled；
  接收结果仍成功，但 Receipt 返回 Closed，Registry 保持 Revoked。

真实 data GET 观察计数在正常、运行中撤销和导出后撤销场景严格为 2；
Grant 前撤销严格为 1。原 provider、控制资源和测试进程均要求有序结算。
仍需独立验证已验证 Grant 后、第二 Core 调用前的撤销边界，以及生产
PreparedSender/Worker 的完整恢复故障与定向停止；不开放 CLI 恢复开关。

## 4. 本轮验收状态

Sprite Rustfmt（根及独立候选）、172 文件规模门禁（600/120）、
5 项门禁自测、4 个邀请样本及 1 个指纹向量、Git diff --check 通过。
本地 cargo check 在共享 Sprite 缓存文件系统 I/O 处等待，未进入有效
编译结果阶段，已停止该轮验证；未取得新增四项实际端到端运行证据，
也没有最终严格 Clippy 结果。
当前仅提交待 CI 候选。不得以 A7.2 的真实 Core 恢复测试通过
代替 A7.3 新控制链路验收；不合并未验收 head，不创建 Tag/Release。

复验命令：

    cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
    cargo test --locked --features invitation --bin sendmer invitation_resume_tests:: -- --nocapture
    cargo test --locked --features invitation --lib resume:: -- --nocapture
