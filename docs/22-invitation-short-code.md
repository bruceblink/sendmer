# E13.1-A1 固定词表、六词生成与规范化候选契约

状态：PR #38 未冻结独立候选已验收并 Rebase 合并。
基线 PR #37 已验收并 Rebase 合并至 0627d42dabb30a950f8cf831aa38aafd94eaa962。
合并前常规 CI 48248893540 20/20、PAKE CI 48248893637 4/4；
合并后常规 CI 48251790231 20/20、PAKE CI 48251790220 4/4 均通过。
不启用生产邀请或修改根 crate 的依赖、Core、现有 CLI、直接 Ticket 和配额。

## 1. 数据来源及固定字节

使用 Joseph Bonneau 为 Electronic Frontier Foundation（EFF）创建的 2016 年 Large Wordlist。
从 EFF 原始 URL 实际下载：

https://www.eff.org/files/2016/07/18/eff_large_wordlist.txt

源文件 108,800 字节，SHA-256：

    addd35536511597a02fa0a9ff1e5284677b8883b83e986e43f15a3db996b903e

保留完整原始 dice-code / word 数据，存放在 adapters/invitation/data/eff_large_v1.txt。
不修改排序、行尾、任何单词或骰子编号。原文件通过独立 Python 核对；
GitHub 上传可使用同一 Git blob SHA 的镜像数据，不接受只匹配词数的替代品。
data/.gitattributes 禁止换行转换；data/NOTICE.md 保留作者、来源及 EFF 原始材料的
CC BY 4.0 International 网站版权政策说明（https://www.eff.org/copyright，除另有说明）。
不是重新声明数据为根 AGPL 许可下的原创材料。

首次使用词表时，核对原始 SHA-256、连续五位六进制骰子编号、
恰好 7,776 个按字典序排列的唯一词、ASCII 小写/连字符及最大 9 字节词长，
失败拒绝生成或解析。实际源包含 drop-down、felt-tip、t-shirt、yo-yo 四个连字符词；
因此不能用只允许 ASCII 字母的过滤器删词，也不能简单将所有连字符替换为空格。
字典及核对结果只初始化一次，无网络依赖。

## 2. 六词生成和失败边界

ShortCode::generate 使用既有可失败 OS 随机源，每次读取独立两字节。
将其解释为大端 u16，拒绝 62,208 至 65,535（含），接受 0 至 62,207（含）。
接受区间长度为 7,776 × 8；接受值 mod 7,776 给出均匀的词表下标。
每词独立、有放回，六词可以重复；不根据词意或相邻词过滤。
理论熵为 6 × log2(7776) ≈ 77.55 bit，前提是系统随机源安全且独立采样；
不是用户手选词、真实攻击成本或完整系统安全性保证。

每词最多 128 次抽取；熵失败或连续拒绝到上限立即失败，不返回部分口令、
不降级为有偏取模。生成后的规范形式使用 ASCII 单空格连接六个原始词。
显示时可由可信本地 UI 按三个词一组排版，UI 不属于本切片。
不提供 Debug、Display、Clone 或序列化；规范化文本及临时随机字节使用 Zeroizing。
expose 仅为明确的本地秘密读取；不得写入日志、URL、信封、事件或自动剪贴板。
调用方保留的输入、库内部及系统副本不受本类型保证。

## 3. 规范化 v1

输入长度 1..256 字节，限定 ASCII 字母、ASCII 空格（0x20）和 ASCII hyphen（0x2D）。
ASCII 大写转小写，允许前后空格和连续空格；空格是明确的字词边界。
连字符可以是原词内字符或词分隔符，严格枚举字典解释：
必须存在唯一的六词解释；空解释、超过或不足六词、歧义、未知词一律拒绝。
禁止单词组开头/结尾连字符、连续连字符、tab、换行、其他控制符、
非 ASCII 空白、Unicode 同形字、全角字母及其他标点。
输出为原词表拼写、全小写、五个 ASCII 空格分隔；保留词内连字符。
搜索最大深度为六词，每步最多检查九个字节的候选边界，第二个解释出现即失败。
不拼写纠错、不模糊匹配、不做 Unicode 自动替换。
两端对同一有效规范化文本使用原 password_scalar，无新增 KSF 或密码算法。

## 4. 词表及规范化版本绑定

迁移尚未冻结的独立 bootstrap offer。原 91 字节 offer（schema 1）不再接受；
现有隔离原型使用的 171 字节 Context 和原低层 RFC/PAKE 测试仍保持原样。
新 offer schema=2，原固定字段不变，端口后追加固定 37 字节描述符：

    wordlist_version:u16 BE=1 (eff_large_v1)
    normalization_version:u16 BE=1
    word_count:u8=6
    wordlist_sha256:32 bytes (原始文件)

总长 128 字节。原 offer 域字符串保持 sendmer/invitation-offer/v1 加 NUL；
schema 数值明确区分版本。任何未知版本、词数或 digest 均拒绝；
不尝试旧 schema、自动回退或协商降级。原 80 字节 hello 不变，
通过完整新 offer digest 重建原 Context，绑定真实发送者发布记录及签名/PAKE transcript。
旧 v1 指纹规则保持，只代表邀请身份；外部可信 pin 仍是必要前提。
原 KSF salt 与参数不改变；版本绑定通过 Context 的 envelope_digest 进入实际 PAKE，
不是修改 KSF salt 或宣称词表 digest 是秘密。

SenderAttempt/ReceiverAttempt::start_pake 接受 ShortCode，复用原 KSF 和角色起始函数。
调用者必须持有相应 KSF 资源许可；typed start 不是用户确认、一次性交付或准入授权。
旧低层 password_scalar/start 函数保留给现有隔离夹具，未作为生产网络 API 冻结。
独立 Python 生成 schema-2 固定 offer 向量，SHA-256：

    a28999950f34e7146c25df4f66c22e9083c9d8bf66b969293eb5b8f0bc0f7d15

测试逐字节篡改追加的 37 字节字段，拒绝原 schema-1 长度，保留指纹固定向量。
真实 bootstrap 测试实际生成六词、接收侧大写转规范形式，双方签名及真实 PAKE 后
仅加密/解密合成 Ticket，不接入生产 Core。剩余单调期限、准入、真实用户确认及
网络所有权必须后续验收，不能据此宣称完整 A1 或 E13.1 完成。

## 5. Sprite 实测（2026-12-09）

环境：sendmer-shutdown-20261126，Linux x86_64。
Rust 1.99.1、Rust 1.91.0 独立库均 14 项通过、0 失败、0 忽略，
两套严格 Clippy 通过。新增六项词表/生成/规范化回归，包括全部 62,208 个
可接受 u16 值的每词八次精确计数、拒绝边界、固定生成向量、重复词、四个连字符词、
非法输入和合成歧义字典、部分随机失败与 128 次拒绝上限。
原 8 项独立库回归保留，真实 bootstrap 改用生成并规范化的真实六词及 typed PAKE。
原始数据实际下载并核对 SHA-256，未删改四个连字符词。
完整 PAKE 80 项通过、0 失败、2 项既有忽略，专项严格 Clippy 通过；
两套 Rust 工具链独立库 Rustfmt、根及专项 Rustfmt、146 文件规模门禁（600/120）、
5 项门禁自测、4 个邀请样本及 1 个指纹向量、Git diff --check 通过。
独立正常图无 test-utils，根正常图无候选密码依赖，根发行清单不包含独立包。
根生产源码、依赖和所有锁文件均无变化。
未重跑完整 Sprite 根工作区，本候选准确 head 的完整普通 CI、原生扩展 PAKE CI
（Rust 1.91、Windows/macOS/Linux）、普通设计/代码审查为合并条件。

日志 SHA-256：

- Rust 1.99.1 独立库测试：d8cb21dd3a8c00b70d454c2b77b491fecbd8b585d765880c132b64fd03dd8856
- Rust 1.91.0 独立库测试：7277dd1a0de79dce33e60cc99cfeb0460ef86a269d376631edb2ace4085117cd
- Rust 1.99.1 独立库 Clippy：e23034aa1998b87c7b2c4f6c3062002810bfc069f87ab8d242e85d95baaacc3a
- Rust 1.91.0 独立库 Clippy：275e1e4bf0059542f03669f951536c9bb7622e09a4d3694383239542c0118817
- 完整 PAKE：22c0df2ec6280f60082a1eec7d295d13cce319f274a29b3e1a5dd5dda1afc8ab
- PAKE Clippy：ea729a255fa49308a2c2435d82c300c9bca8d37fd46da4dc5e53bed145e6511c

复验：

    cargo test --locked --manifest-path adapters/invitation/Cargo.toml --all-targets
    cargo +1.91.0 test --locked --manifest-path adapters/invitation/Cargo.toml --all-targets
    cargo clippy --locked --manifest-path adapters/invitation/Cargo.toml --all-targets -- -D warnings
    cargo test --locked --manifest-path tests/pake-prototype/Cargo.toml --test exchange
    cargo clippy --locked --manifest-path tests/pake-prototype/Cargo.toml --all-targets -- -D warnings

不降低原门禁，不发布版本。


## 6. 合并验收（2026-12-09）

最终候选 head 9d58d10e67f8c04697c9c39a56577335db714649 的常规 CI
48254717292 20/20、扩展 PAKE CI 48254717320 4/4 均通过。
macOS job 148133469619 独立库 14/14、完整 PAKE 80 项通过、0 失败、2 项既有忽略。
普通代码审查完成，[PR #38](https://github.com/bruceblink/sendmer/pull/38)
已 Rebase 合并至 fdffa3884a7af904485ee25150340dd91d114ab4，
主线树 5efbba35a035c5c79e5805e703f10003a2d75712 与 Sprite 实测树一致。
合并后常规 CI 48258750274 20/20、PAKE CI 48258750335 4/4 均通过。
下一切片见 [23-invitation-monotonic-admission.md](23-invitation-monotonic-admission.md)。
