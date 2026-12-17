# E13.2-D：测试专用 Wire GetRequest 观察接口

状态：测试接口原型已完成，完整 CandidateWorker Wire 序列复验待下一切片接入。

基线 main c159da38105dcb7f0b43bdb2adbfbe75efb9af84。PR #101 和 PR #103 已分别完成 Windows 原生恢复与调试器断点验收。现有 BAO FsStore 导出记录可以证明实际导出范围，但不能证明完整序列化 Wire GetRequest。

## 本切片

- 新增 ProviderRequestObserver 和 ProviderRequestObservation。
- 观察点位于 sender provider 事件循环收到 GetRequestReceivedNotify 之后。此时 iroh-blobs 已完成 Wire 请求解码。
- 记录连接标识、请求标识和完整 GetRequest 值。记录顺序保持事件循环顺序。
- 观察器只记录数据。它不能批准、拒绝、延迟、修改或释放请求。
- SendOptions 默认不设置观察器，因此默认发送路径不改变。字段标记为隐藏 API，仅供测试夹具使用。
- 添加顺序和身份保持单元测试。通过 all-features 和 no-default-features 编译检查。

## 下一步

下一候选把观察器接入实际 CandidateWorker sender 子进程。接收端根据独立缓存生成预期序列，发送端保存实际解码的 GetRequest 序列，随后比较：

1. 首轮元数据预检请求。
2. 首轮完整数据请求。
3. 第二轮相同元数据预检请求。
4. 第二轮严格等于缓存缺失范围的请求。
5. 连接标识和请求标识的生命周期。

该证据仍只用于测试。生产目录恢复能力保持关闭。完整 Wire 序列证明完成前，不进入 E13.2-E。
