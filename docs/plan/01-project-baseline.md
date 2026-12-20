# 01 项目基线与总体架构

[返回主线索引](../MAINLINE.md)

## 产品定位

sendmer 是轻量级、安全、可嵌入、支持恢复的点对点文件传输基础设施，同时提供 Rust crate 与 CLI。
它基于 iroh / iroh-blobs，不引入账号、托管存储或后台同步控制面。

## 当前事实基线（2026-12-18）

- 正式版本 v0.14.1；Tag 解引用提交 `568155b773e88fc3c9038b533dba1bd644b16677`。[正式 Release](https://github.com/bruceblink/sendmer/releases/tag/v0.14.1)、[crate](https://crates.io/crates/sendmer/0.14.1)、[发行 CI 11/11](https://github.com/bruceblink/sendmer/actions/runs/48657518159)。
- 最新已验收代码基线 c70183dfe8e30e25247d6214378d749d330f4241（PR #105），候选常规 20/20、PAKE 4/4；独立 main 常规 8/8、PAKE 1/1，见 [93 最终验收](../93-e132d-candidate-wire-sequence.md#最终验收2026-12-18)。
- 历史已验收的代码基线 `b8cea5f5dbec8ba675e5a85121fde48d52028801`，Git Tree `a3720eec371c7f9d6478092d38b38e598d8c999f`。[PR #78](https://github.com/bruceblink/sendmer/pull/78) [全量常规 20/20](https://github.com/bruceblink/sendmer/actions/runs/49208279478)、[PAKE 4/4](https://github.com/bruceblink/sendmer/actions/runs/49208279540)；[独立日常 main 8/8](https://github.com/bruceblink/sendmer/actions/runs/49210947824)、[PAKE 1/1](https://github.com/bruceblink/sendmer/actions/runs/49210947808)。见 [68 最终验收](../68-e132d-directory-resume-signature-design.md#6-最终验收)。此为研发代码基线，不是 v0.14.1 Tag 所指代码。历史基线 `9cdb16c8fc6d94001b8f3cce7a2cb6b40d8cce5f` 的首次 Windows 控制台故障未复现，根因未确认；[原提交复验](https://github.com/bruceblink/sendmer/actions/runs/48933492078) 20/20、[PAKE](https://github.com/bruceblink/sendmer/actions/runs/48933492010) 4/4。
- 2026-12-13 主线 `3eb2fcdd679a1ae58be0eb48774f1132762f1f61` [常规 CI](https://github.com/bruceblink/sendmer/actions/runs/48965871060) 成功、[PAKE CI](https://github.com/bruceblink/sendmer/actions/runs/48965871099) 编译失败。PR #63 的 [常规 CI 20/20](https://github.com/bruceblink/sendmer/actions/runs/49044177258) 与 [PAKE CI 4/4](https://github.com/bruceblink/sendmer/actions/runs/49044177154) 成功，Rebase 合并为 `c67b078c43b0541f42bcc851f2ff9e328b1cd519`，候选与 main Git Tree 均为 `c9c9f3c8f866222dd5f42fd53402972387d4ef56`。合并后 [常规 CI](https://github.com/bruceblink/sendmer/actions/runs/49047205047) 与 [PAKE CI](https://github.com/bruceblink/sendmer/actions/runs/49047205067) 均已通过（20/20、4/4），完成独立 main 验收。
- v0.14.0 历史 Tag 的发行工作流失败，存在未发布 Draft Release，不重写、不补发。macOS 正式资产仅 ARM64。五个正式资产目标为 Linux musl x86_64 / ARM64、Windows MSVC / GNU x86_64、macOS ARM64。普通 CI 的 Linux GNU 测试目标与正式资产的 musl 目标不同。
- 正式二进制启用全部 feature；保留最小、默认与全功能构建，Rust MSRV 1.91。具体版本和依赖以根 Cargo.toml 与锁文件为准。

## 已发布及已验收能力

- 直接 Ticket：文件和目录、iroh 直连/NAT 穿透/relay 回退、BLAKE3、重试、结构化事件、共享上传限速。
- 可选 TM1：空目录及可移植元数据、路径安全、原子导出；不提供符号链接与特殊文件传输。
- 可选持久接收缓存：跨进程恢复、已验证缺失范围、TTL/prune、锁与恢复记录。
- E13.1：已发布单普通文件邀请，手工地址、独立可信完整指纹、六词短口令、双方确认、加密 Ticket 交付、显式签名恢复、签名回执和严格资源结算。目录邀请、自动发现和批量邀请尚未发布。见 [README_ZH.md](../../README_ZH.md)。
- S14.1 工程验收已结束，PR #52–54 已合并；保留签名恢复、导出取消及撤销 Ticket 重复门禁。历史间歇性总调用超时未复现且根因未确定。[证据](../48-v0141-post-release-stabilization.md)、[主线最终记录](https://github.com/bruceblink/sendmer/pull/54#issuecomment-7609119447)。
- R13.1 已取得真实 relay、发送方/接收进程重启、实际缺失 GET、隔离 QUIC 数据故障和双链路路由切换证据。PR #55 已合并且主线通过；候选/主线切换结算分别 6191/6125 ms，主链路切断后转发零字节。[主线实际日志](https://github.com/bruceblink/sendmer/actions/runs/48719763547/job/149763025131)、[最终记录](https://github.com/bruceblink/sendmer/pull/55#issuecomment-7611013450)。物理设备与网络切换不在证明范围。
- A13.1-A 公告参考契约已验收，PR #58 候选及独立主线 CI 各 20/20，15 个平台/工具链作业分别执行七项公告测试；尚无正式发现网络入口。见 [51](../51-a131-discovery-announcement-contract.md) 与 [最终验收](https://github.com/bruceblink/sendmer/pull/58#issuecomment-7616109041)。
- A13.1-B 已完成隔离 Linux multicast 验收；PR #60 的 A13.1-C 未合并，按[关闭审计](https://github.com/bruceblink/sendmer/pull/60#issuecomment-7645525697)保留候选分支，不将发现后续功能记为完成。
- E13.2-A 已完成设计审查。E13.2-B 目录摘要、同源 TM1、双方批准、接收端绑定、缓存复验及 provider 请求边界已完成验收；E13.2-C 目录接收与保存功能已完成研发验收，当前处于 E13.2-D 目录传输取消与恢复，Core 恢复证据、目录签名用途域测试原型及原已批准目录交付的一次性授权测试组合已验收，目录恢复能力与兼容性契约测试原型已通过候选与独立 main 验收，独立认证 bootstrap profile 与控制帧测试原型已通过候选与独立 main 验收，原认证会话与目录恢复能力绑定及新签名用途测试原型已通过候选 CI 并合并，真实认证控制连接及原目录能力交换与资源结算测试原型已通过候选及独立 main 验收，真实 Registry 会话所有权、期限及撤销控制测试原型已通过候选及独立 main 验收，原 Worker、真实 provider 槽及控制结算测试原型已通过候选及独立 main 验收（PR #85），原 SMI4 单次签名许可与取消凭证拒绝已通过候选及独立 main 验收（PR #86），root 测试专用实际超时凭证消费与第二次 GET 核查已通过候选及独立 main 验收（PR #87），合规接收端许可前及验签后但 Core 消费前撤销已通过候选及独立 main 验收（PR #88），真实超时接收端许可拒绝与篡改签名许可已通过候选及独立 main 验收（PR #89），实际第二次 GET 执行中撤销原控制及真实 Core 取消结算已通过候选及独立 main 验收（PR #90），第二次实际可重试空闲超时及一次性许可耗尽已通过候选及独立 main 验收（PR #91），实际恢复后原签名收据及最终 Registry 结算已通过候选及独立 main 验收（PR #92），实际恢复后错误签名收据拒绝及失败结算已通过候选及独立 main 验收（PR #93），实际恢复后有效收据验签与交付完成之间 Registry 撤销已通过候选 CI 并合并（PR #94，独立 main 8/8、PAKE 1/1 通过），真实 CandidateWorker 普通目录接收后原收据成功结算与 Registry 撤销取消对照已通过候选及独立 main 验收（PR #95），有效原收据验签后原控制连接关闭并实际取消结算已通过候选及独立 main 验收（PR #96），PR #105 实际 CandidateWorker 两轮解码 GetRequest 序列及连接代次复验已通过全量候选 20/20、PAKE 4/4 和独立 main 8/8、PAKE 1/1（Windows GNU Nightly 原提交失败作业重跑通过）。该证据不等于原始网络帧字节验证或生产目录恢复。 Windows 测试夹具失败路径已另行记录；尚未发行目录邀请功能，正式 CLI 不自动放开目录输入。见 [06](06-secure-invitation-extension.md)。
- E13.2-D 第 3 项可信本地 profile 选择与 Registry 绑定已完成本地 Windows MSVC 验收：根 workspace 588 passed、0 failed、12 ignored；独立 invitation workspace 默认配置、`core-transfer`、`cli-candidate` 和 PAKE 原型的本地测试、格式、`check` 及严格 Clippy 均通过，详见 [100](../100-e132d-trusted-profile-registry.md)。Legacy 入口继续默认 schema 2 / `SMI3`。DirectoryV1 仅在测试构建中存在，在 PAKE 后、目录摘要和 Ticket/Core 之前失败关闭，旧恢复许可拒绝 DirectoryV1。目录邀请和生产目录恢复仍未开放；本切片未核验跨平台生产接入或远端 CI。下一项是第 4 项真实认证会话能力交换。
- P13.1 原检查点基准、Windows 原生资源采样及独立内容导入切片均已验收。PR #56 的三组检查点及两组实际 1000 文件配对导入通过，原始工件校验与合并后主线门禁均完成；见 [04](04-performance-and-resources.md)。十万独立文件压力测量仍是非阻塞研究。

## 架构与职责

```mermaid
flowchart TD
    CLI["sendmer CLI"] --> ADAPTER["可选适配器"]
    CLIENT["独立桌面 / 移动客户端"] --> ADAPTER
    LIB["Rust 库消费者"] --> API["公开 Core API"]
    CLI --> API
    ADAPTER --> API
    API --> SESSION["发送 / 接收 / 资源所有权"]
    SESSION --> DATA["TM1 / BLAKE3 / 恢复 / 原子导出"]
    SESSION --> EVENT["版本化事件与结构化错误"]
    SESSION --> NETWORK["iroh / TLS / QUIC / Relay"]
    DATA --> FS["本地文件系统与 Store"]
```

Core 负责传输、Ticket、路径安全、生命周期、事件、缓存和导出。可选适配器负责邀请、候选设备定位、文本/批量输入映射及协议转换；未经设计和验收，不引入生产实现。独立客户端负责 UI、权限、选择器、历史、前后台生命周期与自身发布。

sendmer 与 RoamSend 独立开发。AlterSendmer 历史适配记录见 90；不据历史记录推断其当前版本。下游只依赖正式公开 API 与 registry 发行版本，不直接使用 Router、内部缓存目录或底层状态，不以客户端真实窗口验收阻塞 sendmer 一般开发。

## 术语

- Ticket：允许请求特定内容的 bearer capability，不是账号或长期 ACL。
- Transfer Session：一次应用层 send / receive 生命周期，不等同于 QUIC 连接。
- Atomic Export：staging 完整校验后 no-replace 提交最终根，不覆盖、合并或自动改名。
- Persistent Receive Cache：跨进程复用已验证范围，不是目标目录或同步服务。
- Event Envelope / Transfer Error：版本化事件与稳定错误类别，不以内部错误文本驱动业务。

完整旧术语、版本矩阵和历史架构见 [90 历史索引](90-history-index.md)。现行核心契约见 [02](02-core-contracts.md)。
