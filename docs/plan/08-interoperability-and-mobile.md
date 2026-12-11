# 08 I13.1 库接入、互通与移动端

[返回主线索引](../MAINLINE.md)

状态：已有能力与成本评估；生产接入范围未冻结。进入条件：07 验收，适配器/公开 API 边界明确。依据 [05-interoperability-mobile-evaluation.md](../05-interoperability-mobile-evaluation.md)。

- [ ] I13.1-A：公开 Rust API/最小 feature、生命周期与结构化错误接入评审，按实际需求评估跨语言边界，避免暴露内部 Router、Store 和缓存布局。
- [ ] I13.1-B：与 05 统一评估 LocalSend 只读 discovery。LocalSend fingerprint 仅作为独立来源候选，不作 sendmer 邀请身份授权；已完成的发现模块不重复实现。
- [ ] I13.1-C：Android、iOS/iPadOS 前台单次传输的权限、文件选择、取消、恢复和手工/QR 回退设计。真实设备可用时，由独立客户端验证；不在 sendmer Core 复制平台生命周期或 UI。
- [ ] I13.1-D：输出明确平台能力矩阵、接口/错误映射、兼容测试、权限和维护成本报告。依据实测决定是否正式建立独立 adapter，而非默认扩大 Core。

完整 LocalSend upload/download/REST 互通不等同共享 Ticket，需要独立协议映射和安全设计；移动端后台持续传输需要独立系统权限、真实设备及资源验证，不在本阶段承诺。未获得环境时只记录未执行。
