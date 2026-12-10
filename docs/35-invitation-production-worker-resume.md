# E13.1-A7.5 v0.14.0 生产发送 Worker 真实暂停、恢复与结算候选

状态：新专项验收候选，尚未取得本次新增场景的实际编译和运行证据。
基线 PR #41 head e2e4252e6678313bf549343e804ad1309c00278b。

## 1. 已验收基线

上一 A7.4 head 906aad88a83a3c1769d6fe691725da2d095e3aa3 的 provider
测试子模块遗漏 std::net::SocketAddr 导入，触发 E0412/E0425。
修复只补齐导入，不改变任何生产路径、断言、版本或门禁。
准确修复 head e2e4252e6678313bf549343e804ad1309c00278b 的
普通 CI 48459022808 全部 20/20 成功，PAKE CI 48459022822 全部 4/4 成功。
Linux GNU stable job 148854366719 的真实日志确认五个签名恢复与撤销
竞争场景全部通过，根二进制 107 项通过、2 项子进程专用忽略入口。
Rust 1.91 兼容性、严格 Clippy、原生平台及原恢复门禁通过。
这些证据只属于上述准确 head，不替代本次新增测试。

## 2. 真实生产 Worker 专项

新增 Unix 根二进制测试子模块 worker。使用两个独立测试子进程，
分别调用原生产 SenderControl.prepare_file / PreparedReservation.deliver_with_resume
及 ReceiverReservation.receive_file_with_resume，不使用独立 provider fixture，
不修改或替换真实 Ticket，不注入合成 Core 错误，不增加生产故障开关。
发送端使用原单文件 TM1 导入、配额、真实限速、Worker、控制连接、
原一次性签名 Grant 与 Receipt。仅测试 fixture 采用 4 MiB+13 的合成文件、
512 KiB/s 发送限速与 2 s 接收 idle watchdog；生产默认值不变。

接收端真实 progress 达到至少 512 KiB 且尚未完成时，通知父进程。
父进程只向本次启动且仍存活的发送子进程发送 POSIX SIGSTOP。
真实 idle watchdog 必须产生 Timeout / Transferring / retryable=true；
父进程观察已有的脱敏 Core 失败日志后 SIGCONT，避免持续冻结端点关闭。
该日志仅控制故障注入结束，不作为恢复证据或授权。
第一次实际 Failed 终态发生后独立重开原 FsStore，检查尚未完成且至少
256 KiB 实际已验证逻辑字节、没有最终文件。释放测试屏障后，
生产接收适配器独立完成真实 evidence 重开、签名许可验证及第二次 Core。
要求恰有两个 Started 和两个独立 Core session 的终态，第二次 Completed，
实际输出字节匹配、缓存清理、签名回执成功。

新增 test-only fixture_usage 只观察实际 ControlOwner 资源计数，
不改变租约。实际 sender Completed 回调发生时要求原控制连接与 share
仍占用各一个；Worker.join 和 deliver_with_resume 返回后全部资源计数为零。
发送方必须仅有一次 Started 和一次 Completed，原 Registry 保持 Used，
且隔离的 sender TMPDIR 无残留。测试失败由进程守卫终止并回收本次子进程。
合成短口令仅经私有临时目录的引导文件与 stdin 传递，读取后删除文件；
不进入命令参数、日志或生产路径。

## 3. 验收边界

本切片只增加生产 Worker 的真实首次超时、签名恢复、成功输出与 join
候选。生产 CLI、协议、发布配置、Cargo 依赖和锁文件不变。
POSIX 暂停测试仅在 Unix 编译；Windows 尚无对应生产 Worker 故障注入证据。
该测试不直接捕获生产 provider 的 GetRequest，精确缺失范围的 provider
证据仍来自已通过的 A7.2/A7.3/A7.4。生产 Worker 恢复运行中定向撤销、
等待真实取消和租约结算的专项仍开放。不能据此声称生产恢复全部验收。

## 4. 本轮实际状态

根与独立候选 Rustfmt、174 文件代码规模门禁（600/120）、
5 项门禁自测、4 个邀请样本及指纹向量、Git diff --check 通过。
Sprite 本地 Cargo Clippy 再次阻塞于共享缓存文件系统读取，
未输出编译诊断，已请求停止本次验证。新 Worker 测试的编译、严格 Clippy
和真实运行结果仍待最新准确 head CI。不得以先前绿灯代替新切片。
追加原候选 PR #41，不绕过合并门禁，不冻结协议、不发布。

    cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
    cargo test --locked --features invitation --bin sendmer invitation_resume_tests::worker::real_production_worker_resumes_after_process_stall_and_joins -- --exact --nocapture
