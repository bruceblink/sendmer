# 05 A13.1 / D13.1 局域网发现与接入适配器

[返回主线索引](../MAINLINE.md)

状态：A13.1-A/B 已验收；A13.1-C 多接口发现会话与有界候选注册候选，未接入正式 CLI。04 已完成验收，E13.1 已发布能力和现行安全契约保持有效。A13.1 是设计评估，D13.1 是实现，统一使用本文件；不再维护两个独立队列。

## 目标和边界

新增可选 headless 发现适配器，发现候选端点并提供手工回退，不授权传输。Core 不新增发现协议或持久设备信任数据库。客户端负责展示、权限、确认及自己的真实设备验收。

以 [06-local-discovery-adapter-evaluation.md](../06-local-discovery-adapter-evaluation.md)、[05-interoperability-mobile-evaluation.md](../05-interoperability-mobile-evaluation.md)、既有邀请 discovery fixture 和 02 为设计依据。实现前统一契约：公告大小候选 2 KiB、标签候选 32 个 Unicode 标量、schema、临时邀请 ID、过期、公开端口及完整公告指纹（展示层可以截短）；这些是设计候选，经契约验收后用于下一阶段。

## 顺序与退出证据

- [x] A13.1-A：确认威胁模型、字段、资源/频率上限、时钟与过期、畸形消息及稳定错误；编解码/负向 fixture 通过。
  - 独立候选参考契约及编解码测试见 [51-a131-discovery-announcement-contract.md](../51-a131-discovery-announcement-contract.md)。沿用原 64 个小写十六进制字符（256 bit）的完整指纹字段，短指纹仅展示；不得以公告自动建立可信 pin。
  - PR #58 候选及合并后主线各 20/20，实际 15×7 项公告测试各通过；[最终验收](https://github.com/bruceblink/sendmer/pull/58#issuecomment-7616109041)。
- [x] A13.1-B：IPv4 UDP multicast，按接口显式启停、有界发送/接收，禁止全局扫描或后台静默启动；隔离网络测试。
  - 实现、独立锁、真实隔离 socket 证据和验收门禁见 [52-a131-ipv4-multicast-adapter.md](../52-a131-ipv4-multicast-adapter.md)。本阶段仅一个显式 Linux owner/接口；跨接口统一注册、去重、过期、资源预算在 C 处理，其他平台 socket 尚未实现。
  - PR #59 候选及独立主线各 20/20；独立包 11/11，真实 Linux 隔离组播与旧门禁通过。[最终验收](https://github.com/bruceblink/sendmer/pull/59#issuecomment-7616751774)。
- [ ] A13.1-C：会话内候选注册、去重、自发排除、过期及并发容量边界；不把重复公告当可信授权。
  - 候选 [53-a131-discovery-session-registry.md](../53-a131-discovery-session-registry.md)：一个 owner 最多四个显式本地 IPv4，共享收发预算；最多接纳 64 个不同邀请 ID（含失效记录），同 ID 首次观察的字段及源地址不可被覆盖，重复不续期。饱和时拒绝新 ID、保留手工操作；重启不提供持久抗重放。
- [ ] A13.1-D：评估并实现经批准的已知局域网端点 HTTP 注册回退；权限拒绝/不可达时保留手工地址、独立可信指纹、适用 QR 或直接 Ticket 入口。
- [ ] A13.1-E：接入原 E13.1 受保护邀请，公告短指纹、标签和 LocalSend fingerprint 不能替代独立可信完整指纹、PAKE 和双方确认。保护邀请 QR 与 bearer Ticket QR 保持独立。
- [ ] A13.1-F：实际隔离多进程发现、去重、畸形、过期、拒绝/权限、回退及批准路径；普通审查与适用 CI、清理和主线复验。

公告不含完整 Ticket、口令、私钥、长期身份、文件名或内容摘要。不自动启动 PAKE 或 receive；真实设备、Wi-Fi、平台权限和客户端 UI 独立执行并标记证据边界。首批不承诺 IPv6 multicast、完整 LocalSend transfer 或跨网段 rendezvous。

退出：headless 适配器及契约达到适用门禁，失败可回退至已发布直接操作；外部设备/界面证据缺失不误报为通过。v0.15.0 仅为候选范围。
