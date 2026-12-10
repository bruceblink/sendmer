# E13.1-A7.2 v0.14.0 接收端严格恢复资格与第二次 checked Core

状态：未冻结的候选；基线 PR #41 head
e9be65a373cef77253886ff6ed28cdcd1e8dbe65。
不启用正式 CLI 恢复参数、不自动重试、不改变直接 Ticket 路径的既有重试策略。

## 1. 实际失败与资源结算

原 receive_expected_file 保持旧调用及返回语义。
新增仅 manifest + persistent-recovery 时可用的隐藏文档的新增 Core 接口：
receive_expected_file_recoverable、ReceiveRecoveryEvidence、
resume_expected_file 及 CheckedReceiveResult。
它们供独立邀请适配器和根二进制共用，不是生产协议承诺、签名 API 或远端授权。
Core 本身不判断签名；受信任的适配器必须先验证原 Grant 才能消费 evidence。

第一调用明确 opt-in，要求本地绝对 output/cache 路径及持久缓存。
初始只接受实际分类的 Timeout / Transferring / retryable=true 且 Failed
终态；拒绝取消、未分类错误、其他阶段、通用 TransferInterrupted、
非重试错误、未批准文件和已有导出 staging。
通用重试分类可能包含本地配额/存储错误，不作为恢复许可来源。
不改变 Core 内部既有 metadata/download 重试预算、TM1 精确配额、
限速、事件或终态。第一实际 Result 仍为权威，不改写失败。

原 cleanup_failed_receive 维持历史错误语义；
仅恢复候选要求原 endpoint/store shutdown 和缓存 preserve 均成功。
不根据 recovery.json、进度、网络声明、关闭 socket 或原错误是否被保留
推断已经完成资源结算。

## 2. 持久缓存三重证据与消费

仍持有第一独占 lease 时查询实际 iroh LocalInfo，必须有非零已验证逻辑字节
且未完成；记录 canonical entry、实际已验证字节数、完整 GetRequest missing。
这里的逻辑字节包括协议元数据，不声称都是文件 payload。
第一次实际清理成功并释放原 lease 后，再独占重开同一 cache entry 和 FsStore，
重新核对完全相同的真实 missing 与已验证字节。
实际 store shutdown/preserve 也必须成功；任何变化、空/完整缓存、错误或竞争
均拒绝证据。snapshot 仍是 advisory，不是此许可依据。

证据 token 不可 Clone，不暴露 Ticket、签名 key 或可自造的字段。
它保留原 ReceiveOptions、approved root/size 及原 Ticket 文本的内部 digest，
不复制裸 Ticket。第二调用消耗 token；不接受不同 Ticket，
重新使用原设置，取得新独占 lease 后、任何 payload 请求前再次比较 entry、
完整 missing 与已验证字节。已完成或改变的缓存拒绝继续，
不静默降级为全量下载。之后仍执行原真实 checked Core 的完整 TM1
metadata、quota、下载、原子导出和清理；第二次不产生第三次证据。
这些检查不声称阻止不遵守缓存锁的本地恶意进程或所有文件系统竞争。

## 3. 正式适配器接缝

原 receive_file/deliver 默认行为不变。可信本地调用方明确选择
receive_file_with_resume/deliver_with_resume，且配置持久缓存及 idle watchdog，
才可能进入新路径。第一次实际成功直接回原 Receipt，不要求 Grant。
仅第一次实际失败、控制连接仍活跃且存在上述 Core evidence 时，发送原签名
ResumeRequest；验证原 ResumeGrant 和生存边界之后，消费 evidence 调用第二次 Core。
继续持有原 ReceiverReservation、同一 Share lease、同一 opened Ticket、
同一 control Wire、原 summary/identity/approval 和原绝对截止时间。
不会再次执行 PAKE、交付 Envelope、请求 Ticket 或延长 deadline。

两次 Core 使用独立 watch channel 和同一原控制监测。EOF/撤销/过期/owner close
请求协作取消后等待实际 Core future 结算，不脱离后台任务。
第一次被控制中断时绝不发送 ResumeRequest。第二次只返回实际结果；
已成功导出的文件不被回执失败、中断或迟到授权结果改写。
原一次签名 Grant 和原 Receipt 终态规则保持。

Grant 后与网络在途数据/原子导出仍不是分布式原子事务，不能召回 bearer Ticket。
后续必须完成真实原邀请控制 + 实际第一次超时 + Grant + 第二次缺失范围交付
整链的专项验收，并覆盖许可前/后撤销、运行中撤销及导出后回执竞争。
在该验收前不开放正式 CLI 恢复参数、不声称完整生产恢复已通过。

## 4. 新增真实回归与验收命令

Core fixture 使用实际 iroh-blobs provider、TM1 普通文件及持久 FsStore。
真实首次 data GET 获得累计 1 MiB provider throttle 预算后暂停，触发实际
2 秒 idle watchdog（仅 fixture 配置，不改变生产默认值）。
要求第一次真实 Timeout/Failed、无导出、实际已验证字节至少 512 KiB、实际重开、
第二次 provider 的 deserialized GetRequest 等于独立已验证 missing；
最终字节一致、缓存清理且两个不同 Core session 的合法终态。
负向测试覆盖不合格错误/取消/无缓存、修改 Ticket、已完成或变更 cache；
测试构造的部分 store 只用于负向证据检查，不冒充实际首次网络失败。
独立实际邀请双进程新增 opt-in 首次成功直接交付，不要求恢复许可的回归。

    cargo check --locked --features invitation --all-targets
    cargo clippy --locked --features invitation --lib --bin sendmer -- -D warnings
    cargo test --locked --features invitation --lib resume:: -- --nocapture
    cargo test --locked --features invitation --bin sendmer opted_in_receive_success
    cargo test --locked --manifest-path adapters/invitation/Cargo.toml --features cli-candidate --all-targets
    cargo check --locked --no-default-features --lib

既有 Windows recovery range 精确门禁不改。基线 PAKE CI 48434278133 成功；
普通 CI 48434278127 中 macOS nightly job 148768771226 被取消，
其余 job 成功，仍不满足全门禁合并条件。

## 5. 本轮实际验收状态（2026-12-10）

Sprite Linux x86_64 / Rust 1.99.1。
共享生命周期独立 rustc --edition=2024 -D warnings --test 编译及实际运行 32/32；
三个 workspace 的 Rustfmt、171 文件代码规模门禁及 5 项门禁自测、
4 个邀请样本与 1 个指纹向量、Git diff --check 均通过。
根/独立适配器 Cargo manifest 与三个锁文件无变化。
本轮 cargo check --offline --locked --features invitation --all-targets
在 Sprite 文件系统读取处持续 I/O 等待，尚未进入编译，已请求停止。
因此未取得新增 Core/适配器编译、严格 Clippy、真实 provider 两次接收、
缓存变更负向及 opt-in 交付的运行结果；上述新增测试均为待验收。
不得以原 A7.1 的 PAKE 成功、生命周期 32 项或静态门禁代替 A7.2 运行证据。
作为候选追加 PR #41；以最新准确 head 的完整普通、PAKE、MSRV 及原生 CI
和代码审查为合并门禁。不合并、不冻结协议、不创建 Tag/Release。
