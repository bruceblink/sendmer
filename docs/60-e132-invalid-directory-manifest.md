# E13.2-C：接收端无效目录清单拒绝

状态：已验收（2026-12-13，第 5 节）。原候选已验收基线 main 45986034314bbb0ecf9cbc9f60f89702ed11ee25，
Git Tree 43aa9fe4ee730bdbdb55d5cd6097db6e60eaaeef。
[阶段计划](plan/06-secure-invitation-extension.md)，[前置验收](59-e132-directory-receiving-saving.md)。

## 1. 范围

只扩展 Core 接收测试及文档，不改生产验证器、协议、缓存、认证、默认参数、版本或 CI。
复用已有真实本地 iroh Provider 和 GET 拦截观察器。测试端直接序列化非法清单，
使实际接收入口必须验证收到的字节，而不是让可信发送端先拒绝测试输入。
构造与真实 Provider 根 hash、清单长度、清单 SHA-256 和实际载荷大小一致的检查期望；
直接调用 receive_expected_directory，不声称执行完整 PAKE 邀请或授权了恶意真实用户。

十类负向输入：不支持的清单版本、非法根组件、非法条目组件、路径内分隔符、
编码后的非法组件、条目不在根目录内、缺少父目录、无效时间戳、非法载荷名称、
不完整 JSON。每类测试要求实际错误链命中相应校验规则，而非因其他摘要不匹配提前失败。

## 2. 实际接收与请求证据

每类测试均要求：
- 唯一失败终态为 remote_rejected/metadata/nonretryable，不进入 Transferring 或 Exporting。
- 实际 Provider 请求严格等于三项既有元数据预检请求，不发完整载荷 GET。
  经验证的子 Blob 大小探测可能读取末块，因此不是零载荷字节证明。
- 输出目录为空，无额外目标目录或 staging 条目，临时根外部哨兵内容不变。
- Provider 及观察任务关闭。合法清单正向对照要求相同三项预检及完整载荷 GET，
  实际保存的文件内容一致。

测试中所有路径和清单数据均为临时目录内的合成数据；不访问真实用户文件。
本切片不证明任意路径别名、全部 Windows 特殊路径、缓存组合或并发文件系统竞争，
也不等同于保存过程中发生故障后的清理验证。

## 3. 本地验收

Linux Sprite，Rust 锁定依赖离线验证：

    cargo test --locked --offline --no-default-features --features manifest,persistent-recovery --lib directory_wire_ -- --nocapture
    cargo test --locked --offline --no-default-features --features manifest,persistent-recovery --lib
    cargo clippy --locked --offline --no-default-features --features manifest,persistent-recovery --lib --tests -- -D warnings

真实 Provider 专项三项通过，其中新增测试含十类拒绝及合法对照；
日志十类均为 get_count=3、exact_preflight_prefix=true、bulk_gets=0。
完整 Core feature 组合 248 passed、0 failed、2 ignored（既有忽略项）。
严格 Clippy、Rustfmt、213 个代码文件规模与 diff 检查通过。
前两次首次构建限时退出，随后准确源码编译完成并实际运行测试。

## 4. 候选门禁

候选常规 CI 20/20、PAKE 4/4，核对 Linux/macOS/Windows 实际新增测试日志；
审查、Rebase、准确 main Tree 及独立 main 复验通过后才关闭本切片。
E13.2-C 仍有保存过程中故障清理等验证，不进入 E13.2-D，不发行。

## 5. 最终验收

候选 61a5de7cae7433332db160eb968c32bc24548546，
Tree 5a4baa95ec1e897fa38cf340116fb8e0da03333f；
[常规 CI 20/20](https://github.com/bruceblink/sendmer/actions/runs/49094345649)、
[PAKE 4/4](https://github.com/bruceblink/sendmer/actions/runs/49094345635) 首次运行通过。
[PR #69](https://github.com/bruceblink/sendmer/pull/69) Rebase 合并为
ddf1ba62a23b625724fd39f5fe0e58f893b091e3，Tree 与候选一致。
独立 main [常规 CI 20/20](https://github.com/bruceblink/sendmer/actions/runs/49096647952)、
[PAKE 4/4](https://github.com/bruceblink/sendmer/actions/runs/49096647987) 均首次通过。

- 实际 [Linux GNU](https://github.com/bruceblink/sendmer/actions/runs/49096647952/job/151025100995)、
  [macOS ARM64](https://github.com/bruceblink/sendmer/actions/runs/49096647952/job/151025100965)、
  [Windows GNU](https://github.com/bruceblink/sendmer/actions/runs/49096647952/job/151025101126)、
  [Windows MSVC](https://github.com/bruceblink/sendmer/actions/runs/49096647952/job/151025101100)
  stable 日志确认三项目录 wire 测试及 130/35 口令解析自测通过。
- 每类实际 GET 证据来自本地 --nocapture；CI 成功测试输出被捕获，
  不宣称 CI 日志打印了每类 GET 细节。
- 无效清单拒绝切片完成独立 main 验收，E13.2-C 保持开启，
  继续 [61](61-e132-directory-save-failure.md)。
