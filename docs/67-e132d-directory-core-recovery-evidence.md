# E13.2-D：目录 Core 恢复凭证与严格结算

状态：已完成候选和独立 main 代码及 CI 验收（2026-12-13，第 5 节）；未接入邀请。
基线 main 7cf53aa9b86439161f7a92e9a66ae2af1cc42b24，
Git Tree a0cd76977197d1feb326a41909687e9de1e1e8a9。
[恢复证据设计](66-e132d-directory-recovery-evidence-design.md) · [核心接口合同](plan/02-core-contracts.md)。

## 1. 生产 Core 接口与边界

将 PR #76 的测试缓存观察逻辑迁入独立的目录恢复模块，并由原测试复用。
仅 manifest 和 persistent-recovery 同时启用时暴露 doc(hidden) 的受信适配器接口：

- receive_expected_directory_recoverable：返回原始结果及可选不可克隆 DirectoryRecoveryEvidence。
  捕获只接受已批准目录、失败终态、可重试 Transferring Timeout、无活动 staging 和实际缓存租约。
  捕获观察后调用原严格资源清理；清理成功且重新取得实际独占租约、观察一致、路径一致、无调用方取消，
  才生成证据。失败清理或观察失败不改变原始失败，不产生证据。
- resume_expected_directory：按值消费凭证，核对原 Ticket 摘要与原路径解析结果，
  在实际新租约内再次核对完整批准期望和缺失范围，之后才进行既有远端 TM1 预检和数据传输；
  不返回下一凭证。原单文件恢复类型和捕获资格保持不变。
- 普通目录 receive_expected_directory 仍使用 Disabled。生产邀请适配器未调用新增接口，
  原 read_delivery_reply(false) 仍拒绝恢复请求。凭证只是可信本地证据，不是签名授权。
  绝对期限、身份、原双方批准、邀请/尝试 ID、旧 provider 槽和授权撤销仍须由适配器负责。

路径分离和规范解析复用现有 RecoveryPaths；不承诺防止有权写本地存储的进程的恶意路径竞争。
调用方必须独立验证网络授权；本切片没有新增 wire、签名用途域、用户开关、缓存持久授权或协议兼容行为。

## 2. 有界观察

保留根、集合、规范 TM1 清单及所有目录期望字段校验。分别统计实际已验证文件载荷，
完整载荷和元数据-only 不产生观察。未知验证尺寸时，仅接纳已批准尺寸内有限完整非末块，
保持精确集合/Raw 缺失范围一致。

可选证据的保守初始上限：1024 文件、4096 清单条目、8192 累计缺失范围边界；
既有元数据和 8 MiB 清单上限不变。每次完整异步观察使用 3 秒 timeout。
上述上限只影响证据，不缩小普通目录传输。范围限制在实际 Store 返回结果后核对，
不等同于 iroh 内部内存分配硬上限；3 秒 timeout 不能抢占同步解析。
本轮验证边界和小规模真实场景，未测量大目录观察性能或所有关闭竞争。

## 3. 本地验收与实际网络证据

Linux Sprite、锁定依赖离线验证：

    cargo test --locked --offline --no-default-features --features manifest,persistent-recovery --lib directory_recovery_ -- --nocapture
    cargo test --locked --offline --no-default-features --features manifest,persistent-recovery --lib checked_directory_cancellation_preserves_real_partial_cache -- --nocapture
    cargo test --locked --offline --no-default-features --features manifest,persistent-recovery --lib
    cargo clippy --locked --offline --no-default-features --features manifest,persistent-recovery --lib --tests -- -D warnings
    cargo clippy --locked --offline --no-default-features --features manifest --lib --tests -- -D warnings
    cargo check --locked --offline --no-default-features --lib

六项专项通过：真实持久缓存观察、未知尺寸边界、预算上限、真实 Provider 传输空闲超时
获取本地证据及消费、Ticket 变化和已完成缓存变化拒绝。
真实 Provider 第一次数据请求在传输实际部分载荷后停滞，触发现有空闲超时及严格清理。
首文件 65,536 字节完整，第二文件 999,424/4,194,317 字节已验证。
重新取得实际缓存租约后读取真实缺失范围；显式消费本地证据后，第二次数据 GET 精确等于该范围，
原目录结构及内容完整、原无关文件不变、缓存清除。该调用不模拟真实签名许可。

两个负向网络场景使用真实超时后取得的凭证；变更 Ticket 或将缓存补为完整时，
拒绝发生于 Preparing，实际 Provider GET 数量不增加。真实取消回归改用显式捕获接口，
确认取消不产生证据；后续既有显式直接 checked Core 正向对照仍通过。
全量 Core 256 passed、0 failed、2 existing ignored。
严格 Clippy 两种 Feature 组合、无默认 Feature 编译、Rustfmt、222 个代码文件规模及 diff 检查通过。
两次初始编译触及外层执行期限，随后实际编译及测试成功；
严格 Clippy 发现新接口首段文档过长，调整文档段落后检查通过。

## 4. 验收与下一步

生产 Core 变化可能影响独立邀请依赖，使用 ci/full- 全量常规 20 项和全量 PAKE 4 项。
核对真实平台专项日志、旧单文件及已禁用目录恢复回归、审查、Rebase 与日常 main 8+1。
随后独立审查目录签名用途域、字段精确编码、版本兼容与一次性许可，
验证旧 provider 槽释放、取消、撤销、过期、重放和错误绑定；未验收前不调用生产邀请恢复接口。
E13.2-D 保持开启，不创建 Tag 或 Release，正式版本保持 v0.14.1。

## 5. 最终验收

[PR #77](https://github.com/bruceblink/sendmer/pull/77) 已 Rebase 合并。
候选 `69f2bf1bd17903299be8dbb624a7989dc92c87f4`，
Git Tree `3e0baf1de9dee9801127b7b6f6b9c76723c4cdd1`（候选树见
[人工验收记录](https://github.com/bruceblink/sendmer/pull/77#issuecomment-7674687497)）。
[候选常规 20/20](https://github.com/bruceblink/sendmer/actions/runs/49124131009)、
[候选 PAKE 4/4](https://github.com/bruceblink/sendmer/actions/runs/49124131145) 首次通过。
实际 main `022a75bf939411c8f95dbcd46c799473aac8d97f`，本地核对 Git Tree 相同；
[独立日常 main 8/8](https://github.com/bruceblink/sendmer/actions/runs/49125671734)、
[独立 PAKE 1/1](https://github.com/bruceblink/sendmer/actions/runs/49125671724) 全部通过。
2026-12-14 再核对全部作业和三个原生平台及 Linux PAKE 实际日志；
Linux PAKE 的目录禁用恢复回归通过，106 passed、0 failed、1 existing ignored。
上一轮人工记录已核对候选五平台专项，Codex 自动审查摘要仍显示运行中，
不能计为已完成的自动审查。未进行真实目录网络恢复测试。
下一切片见 [68](68-e132d-directory-resume-signature-design.md)。
