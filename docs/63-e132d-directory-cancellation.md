# E13.2-D：真实目录接收取消与部分缓存验证

状态：候选（2026-12-13）。从阶段文档合并后的 main a11034dd01e18a3798c5215d18b12529e2ad4019、
Git Tree fb99358be386c2bec8cdf8b34b4b4d93735a3419 开始。
[阶段计划](62-e132c-exit-e132d-plan.md) · [工程验收规则](plan/03-quality-and-release.md)。

## 1. 范围

仅增加 Core 目录接收测试及文档，复用真实本地 iroh Provider、合法 TM1、
ReceiveDirectoryExpectation、现有 watch 取消信号、持久缓存及请求观察器。
两个文件分别为 65,536 字节和 4,194,317 字节，另有一个嵌套目录。
Provider 对实际传输字节限速，接收进度达到 512 KiB 且未完成时发出取消信号；
不模拟返回错误、不注入生产故障、不增加网络权限。实际持久范围以重新打开的 Blob Store 为准，
不依赖进度事件或 recovery.json 的声明。

## 2. 验收合同

- 首次真实接收产生非零、未完成传输进度，返回取消错误，同会话唯一 Cancelled 终态；
  未进入 Exporting，目标目录不存在，输出父目录仅保留原有无关文件。
- 取消后重新取得同一缓存的独占租约，打开实际 Store：首个载荷完整，
  第二个载荷至少有 128 KiB 实际已验证数据且未完成，集合也未完成。
  记录实际缺失 GetRequest；关闭 Store 并保留租约对应缓存。
- 首次 Provider 请求严格为三项既有元数据预检及一个实际完整数据 GET；
  不允许取消后自动第二次数据请求。
- 独立显式调用现有 checked Core 接收作为正向对照，仍使用可信测试 fixture 的同一目录摘要。
  再次执行三项元数据预检，实际数据 GET 与之前从重新打开 Store 取得的缺失范围完全相等。
  正向对照完整保存两个文件及嵌套目录、保留无关文件、清除缓存，
  新会话唯一 Completed 终态。关闭 Provider 并回收观察任务。

该显式 Core 对照不是取消后的邀请授权，不发送或验证 ResumeRequest/ResumeGrant，
不新增生产恢复接口，不证明实际认证目录控制中断或发送方撤销时的资源计数。
既有单文件恢复限制与目录恢复请求禁用保持不变。

## 3. 本地验收

Linux Sprite，锁定依赖离线执行：

    cargo test --locked --offline --no-default-features --features manifest,persistent-recovery --lib checked_directory_cancellation_preserves_real_partial_cache -- --nocapture
    cargo test --locked --offline --no-default-features --features manifest,persistent-recovery --lib
    cargo clippy --locked --offline --no-default-features --features manifest,persistent-recovery --lib --tests -- -D warnings
    cargo clippy --locked --offline --no-default-features --features manifest --lib --tests -- -D warnings

首次编译及后续修订编译各有一次外层限时退出，复用编译缓存后实际完成。
初始专项通过、连续复验 5 次通过；初始首个完整载荷及第二文件部分范围证据为
540,672 字节，连续复验为 524,288 字节。
严格 Clippy 发现两个测试观察器 MutexGuard 释放时机问题，代码规模检查发现一个测试函数超限。
通过提取断言辅助函数并显式释放锁修复，未调整生产代码或门禁。
修订后的准确版本重新通过专项（第二文件 524,288 字节已验证）与完整 Core 回归：
250 passed、0 failed、2 existing ignored。
两种 feature 组合严格 Clippy、Rustfmt、216 个代码文件规模和 diff 检查通过。

## 4. 远端验收及下一步

选择同仓库 ci/full- 分支，执行全量常规 CI（20 个作业），验证不同原生平台及工具链的
取消、缓存重开和真实缺失范围断言。独立 PAKE 工作区、生产 Core、共享邀请源码、
锁文件无变化，按已生效的路径策略不自动触发 PAKE；不把未运行的 PAKE 当作成功。
合并前核对准确 head、全部适用作业、原生测试日志和审查线程；合并后核对实际 main Tree
及适用日常 CI。无须为这项 Core 测试重复执行未受影响的发布演练。
后续先验证实际认证目录传输的控制连接中断、撤销、拒绝重复授权及资源结算，
再设计目录专用恢复凭证和一次性签名许可；不放宽单文件限制，不进入 E13.2-E。
不创建 Tag 或 Release，正式版本保持 v0.14.1。
