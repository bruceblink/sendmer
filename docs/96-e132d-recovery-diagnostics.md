# E13.2-D：目录恢复凭证拒绝阶段诊断

状态：PR #108 已合并并完成研发验收。基线 df7769e9f98a8959074df96ed5788aeef0660754（PR #107）。

Windows MSVC beta 曾发生原有 root 目录恢复测试未取得严格结算证据，日志出现 iroh-blobs 0.103.1 BaoFileStorage poisoned storage panic；原提交复跑通过，根因未确认。

本切片为目录凭证捕获、严格清理、重开租约/存储/验证/关闭/保留以及元数据、根范围、载荷范围和观察超时增加静态阶段标签。诊断不记录路径、Ticket、哈希或底层错误文本，不改变原结果、超时、凭证资格、资源结算或授权。root 合规接收端子进程仅启用该模块 WARN 日志，新增结果保持单测。不是对依赖存储异常的根因修复。

全量候选常规 20/20、PAKE 4/4；Rebase 后独立 main 8/8、PAKE 1/1。生产目录网络恢复保持禁用，不进入 E13.2-E。

## 最终验收（2026-12-18）

- 候选 3c942c51056fb90adcc98518f4713b0c46b412a1：[常规 20/20](https://github.com/bruceblink/sendmer/actions/runs/50241354890)、[PAKE 4/4](https://github.com/bruceblink/sendmer/actions/runs/50241354846)。首次 Windows GNU stable 两项原有 Core idle recovery 测试未取得严格结算凭证；[原提交失败作业复跑](https://github.com/bruceblink/sendmer/actions/runs/50241354890/job/154960511929)实际通过。根因未确认。
- Rebase main 22bb4865371918417d26ccc986e668834e6b6005，七个变更文件 Blob SHA 一致；[独立 main 8/8](https://github.com/bruceblink/sendmer/actions/runs/50244234095)、[PAKE 1/1](https://github.com/bruceblink/sendmer/actions/runs/50244234033)。
