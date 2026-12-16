# E13.2-D：root 实际目录恢复测试夹具的缺失请求与停顿绑定

状态：PR #97 已 Rebase 合并并通过独立主线验收。基线 main：d14224202c90303189612893200a5d5c1b74bc23。验收 main：0923593f84126e274926790e586ca36a92efd4c7。
上一切片：[86](86-e132d-worker-receipt-control-close.md)。

## 动机与已知事实

PR #96 首轮 macOS ARM64 Stable 的既有 `registry_directory_real_second_timeout_exhausts_original_signed_grant` 意外收到第二次成功结果，未产生预期停顿；单作业重跑完整通过。首次失败没有足够的请求级证据，尚不能认定确切原因。现行 root 测试夹具仅以第四、第八次 GET 与保留的连接/请求标识定位停顿；iroh-blobs 0.103.1 的 throttle 通知在数据叶片发送后产生。因此增加实际缺失范围绑定、请求标识生命周期与停顿前数据预算证据，而非通过重跑、延长超时或删除断言消除失败。

## 范围与约束

- 首次实际 Core 超时后重开 FsStore，独立读取验证过的缓存字节和 `GetRequest` 缺失范围。在签发原 grant 前记录预期第二次数据 GET。第二次暂停仅绑定该实际请求；不因序号本身授权暂停。
- 以真实连接与请求标识追踪当前 GET，后续 metadata GET 清除复用标识上的旧 gate，连接关闭仅清除对应连接。新增三个纯单元测试覆盖复用、独立缺失匹配与连接清理。
- 保留第一次 1 MiB 停顿和第二次 1 MiB 停顿阈值、既有 pacing 及超时期限。对两项真实第二次停顿模式，独立验证缓存仍留下超过 2 MiB 的数据预算；记录实际停顿时已确认的字节数及合成夹具 GET 序号、请求和 probe，供失败诊断。
- 不放宽原八次 GET、精确缺失范围、真实第二次 Timeout 或 Cancelled、缓存实际进展、原 grant 耗尽、无第三次 GET、资源计数归零等断言。此切片不改生产代码、协议、正式接口、CI 门禁或权限。

## 验收

- 三项请求标识纯单元测试与格式、代码规模检查通过；Sprite 完整传输测试在 300 秒限制内未输出测试结果，退出码 124，观察到 Cargo 处于磁盘 I/O 等待；未取得完整传输验收证据。
- 候选常规 [CI](https://github.com/bruceblink/sendmer/actions/runs/49753596128) 20/20、[PAKE](https://github.com/bruceblink/sendmer/actions/runs/49753596124) 4/4；已逐项核验 Linux GNU、macOS ARM64 和 Windows MSVC 原生 root 十项实际目录恢复、三项实际 CandidateWorker 原收据及既有 Worker/取消/收据绑定回归。重点核对第二次超时和执行中撤销的实际停顿、缓存增长、恰好八次 GET、无第三次 GET；日志提供诊断而非替代断言。
- Rebase 后独立 [main CI](https://github.com/bruceblink/sendmer/actions/runs/49756917996) 8/8、[PAKE](https://github.com/bruceblink/sendmer/actions/runs/49756917847) 1/1 均通过，三平台原始日志已复核；macOS ARM64 Stable 作业 153281911758 最终成功。单次通过只能说明当前候选通过，不能保证间歇性问题永不复现。

保持生产目录网络恢复禁用，后续真实 CandidateWorker 超时与缺失范围恢复仍需独立可控的 provider 阻塞方案。不进入 E13.2-E，不发行目录邀请。
