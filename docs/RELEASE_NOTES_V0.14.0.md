### 用户可见变更 / User-facing changes

#### 中文

- 新增可选的交互式单文件邀请 `sendmer invite send` 与 `sendmer invite receive`。
  需要手工提供可达控制地址、独立可信的完整发送方指纹、六词短口令和双方明确批准。
- 默认禁用签名恢复。双方可显式选择一次签名恢复，要求实际符合条件的首次超时、
  已验证部分缓存、旧接收连接释放、原发送端许可及原邀请有效期。
- 加强控制连接、PAKE/KDF 工作、准备及发送资源预算；严格处理撤销、过期、
  断连及发送资源结算失败。输出目录与持久缓存目录不得相互包含。
- 保留直接 Ticket、目录传输、既有 TM1、缓存及默认 CLI 特性行为。
  正式二进制构建使用 all-features；从源码使用邀请需启用 invitation 特性。
- 邀请仅支持单个普通文件；不包含自动发现、目录邀请、批量、桌面端或浏览器。
  可信指纹必须独立核验，短口令不得记录到日志。
  已交付 bearer Ticket 不能被远程召回，持久缓存不是加密保险库。

#### English

- Add optional interactive single-file invitations via `sendmer invite send` and
  `sendmer invite receive`, with a manually reachable control address,
  independently trusted full sender fingerprint, six-word code and explicit
  approval on both peers.
- Signed recovery is disabled by default. One explicitly allowed recovery
  requires an eligible real first idle timeout, verified partial cache,
  release of the original receiver slot, the original sender's signed grant
  and the original invitation deadline.
- Bound connection, PAKE/KDF, preparation and sharing resources; handle
  revocation, expiry, disconnect and checked sender cleanup failures.
  Output and persistent cache directories must not overlap.
- Preserve the direct Ticket and directory commands, TM1, cache behavior and
  default feature set. Release binaries use all features; source builds must
  enable invitation explicitly.
- Invitations support one regular file, not discovery, directory invitations,
  batching, desktop or browser UI. Verify the fingerprint independently,
  keep the short code out of logs, and treat an issued Ticket as a bearer
  capability that cannot be recalled remotely. Persistent cache is not an
  encrypted vault.

### 验证范围 / Verification scope

Linux、macOS 与 Windows 原生终端、授权和资源边界回归已建立；
独立 TCP 故障测试覆盖 Unix，独立 QUIC netem 数据故障覆盖 Linux。
这些是工程回归证据，不是独立密码学审计、系统级 DoS 保证或真实跨设备
网络性能认证。五目标发行资产、正式签名及安装验证仍以实际发行门禁为准。

Native terminal, consent and resource-boundary regressions cover Linux, macOS
and Windows. Independent TCP faults are exercised on Unix; isolated QUIC
netem faults are exercised on Linux. These are engineering regressions, not
third-party cryptographic certification, system-wide DoS guarantees or
cross-device network performance certification. The actual release gates
govern all five distribution targets, formal signatures and installation.
