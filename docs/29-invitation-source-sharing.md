# E13.1-A5 v0.14.0 共享邀请实现与正式打包接缝

本切片基于 PR #41 的第四个远端提交
8756988b72b327291534ea7539b102a93dd65a0e，Git Tree
75f744e76846514a708dc9b9ad5680f9371f79ab。
其内容与此前 Sprite 的已验收 CLI 候选提交完全一致。

## 1. 设计边界

独立 adapters/invitation 包依赖根 sendmer Core。不能反向让根包依赖
独立适配器，否则构成 Cargo 循环。将唯一实现移入根包可包含的共享目录：

- shared/invitation/adapter：邀请控制、密码学、短口令及 Core 组合源码。
- shared/invitation/cli：统一终端交互源码。
- shared/invitation/data：原始 EFF 词表、许可声明和换行属性。

独立适配器的 lib.rs 是原公开候选接口的薄 facade；二进制只调用共享
CLI entry，仍使用原独立 crate。共享实现使用相同的模块根；
生命周期契约测试改为相对模块引用，以同时兼容独立与根测试。
没有复制实现、改变独立 Cargo 依赖、根 Cargo 依赖/锁文件、
根现有 CLI/API、正式 release 或 install 工作流。
词表字节及许可声明未变。

下一切片直接在根包中编译共享邀请模块与 CLI，
并使其与根 Core 单向调用；需明确可选特性与 Rust 1.91 MSRV、
保持现有命令及公开 API、验证发布包内真实命令。
本切片不声称正式 CLI 已可用，不冻结协议或创建 Release。

## 2. 回归修复

首次迁移编译发现共享 Registry 测试的绝对模块路径；
严格 Clippy 发现共享 CLI 私有模块中的冗余 pub(crate)，均已修复。
首次完整测试 77 通过、3 失败、1 忽略。
三项真实跨进程交付测试通过固定测试名启动接收子进程；
模块迁移后 libtest 名称发生变化，旧过滤条件没有匹配任何测试，
导致接收方没有实际启动并触发父进程的原 45 秒门限。
改为 module_path! 派生当前模块测试名并去除 libtest 不显示的 crate 前缀。
不延长任何超时，不改变生产路径或放宽真实测试断言。

## 3. 打包门禁

PAKE CI 增加 Linux stable 的根 package list 核查：
每个 git 已跟踪的 shared/invitation 文件都必须包含在 cargo package --list，
同时禁止将独立适配器 Cargo 包目录误装入根发行包。
当前 33 个文件全部通过；词表 SHA-256：
addd35536511597a02fa0a9ff1e5284677b8883b83e986e43f15a3db996b903e。
此项只证明打包清单，不等于正式发行包可构建的最终验收。

## 4. 既有远端验收边界

第四个 head 的扩展 PAKE CI 48313572828 成功。
普通 CI 48313572817 共 20 个 job，19 成功、1 失败。
Windows MSVC stable 的 job 148336866635 失败于
recovery_ranges::persistent_receive_cache_proves_actual_missing_range_request，
初始 provider request 数为 3，期望 2。
该 head 的 CLI 候选变更未修改根恢复路径。
失败日志缺少额外请求的类型，无法证明是 metadata 或 payload 重试，
因此不修改计数断言、不放宽门禁、不称故障已修复。
最新准确 head 仍须完成完整 CI、代码审查及该恢复范围回归。

## 5. 本地验收结果

Linux x86_64 Sprite，Rust 1.99.1。修复测试入口后重新运行：
- cli-candidate all-targets：80 项库测试通过、1 项子进程专用忽略入口；
  实际六个独立接收子进程均通过。CLI 单元 3/3、进程 2/2。
- 实际双伪终端完整 smoke 全通过，普通/空文件、双方拒绝、
  错误指纹/口令、中断、过期、隐藏输入和终端恢复。
- 根 std-only 生命周期契约实际 32/32，通过 rustc --test
  tests/invitation_lifecycle.rs 执行。
- 候选编译、严格 Clippy 在子进程测试名称修复前通过。
  最终源码已实际编译并完成上述全组合测试；最后一轮默认特性单独测试
  因 Sprite Cargo 进程 I/O 等待未完成，最终 Clippy 复验也未完成。
- 格式、代码规模 167 文件及门禁自测、邀请设计 fixtures、Actionlint、
  根打包清单检查通过。根完整 workspace、MSRV 和跨平台以新 head CI 为准。

日志 SHA-256：
- CLI 组合：1014550ae75d4c0043c99997f53840dfee334999e6e14edd65d14669f814c5d0
- 实际 PTY：ca1690dd8c3bcf59b5b5f2bfc5a2432930516f1a3e10ec2f0ea062f5a6a9faa0
- 根生命周期：355a88f2cbc7f8d8de5b3a33d5d671b7326a4d3485b279074fb391fde2d46c6f

追加候选 PR，不合并未验收 head，不创建 Tag/Release。
