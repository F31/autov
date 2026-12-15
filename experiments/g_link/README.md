# GLink 授权直链安全初始切片

本 crate 是 S0 GLink（build-base-v092#1.7）的隔离实验夹具，用本地 loopback HTTP/HTTPS 服务验证授权直链下载的安全拒绝与失败语义。它不是正式 `source.fetch`/导入实现，不被生产 crate 引用，也不能据此宣称生产 SSRF 安全。

完整证据与结论见 [GLink 报告](../reports/GLink-2026-12-15-link-security-slice.md)。

## 覆盖范围

- 仅允许 `http`/`https`；拒绝其他 scheme、userinfo、反斜杠、非 ASCII、单标签主机名、数字 TLD 与畸形端口。
- 每次解析得到的全部地址都过策略检查（环回、私网、链路本地、元数据、IPv4 映射 IPv6、6to4/Teredo/NAT64、文档/基准/组播/保留地址）；任一地址不合格即拒绝整台主机。
- 连接使用已校验地址并固定 IP，不在校验后再次解析；HTTPS 使用 rustls 校验显式信任根与 URL 主机名（SNI），不使用系统根证书。
- 每跳重新校验；跨 origin 重定向必须预先授权；相对重定向不继承旧 query；不发送 Authorization/Cookie。
- 流式下载限额（含 chunked 与 close-delimited）、超时、协作式取消、响应头上限；压缩响应直接拒绝。
- 声明 `Content-Type` 与字节签名交叉校验；HTML 登录页/网页/HLS 返回 `unsupported_source`；ZIP/未知二进制拒绝。
- 只有完整下载、类型校验、哈希完成并提交后才登记 ready 资产；失败、超限、超时、取消均清理 staging 且不登记资产。
- RightsRecord 分别记录 access/use/commercial/distribution/attribution；未知商用/分发/署名保持 unknown。
- 事件与错误只用脱敏 URL（查询串整体移除）和固定 SHA-256 指纹；只有发往原授权 origin 的请求行携带签名 query。

## 目录

```text
experiments/g_link/
├── Cargo.toml / Cargo.lock      # 独立 workspace；不修改 experiments/Cargo.toml
├── src/                         # 类型化夹具实现
│   ├── url.rs                   # 严格 URL 解析、origin、脱敏、指纹、重定向解析
│   ├── policy.rs                # IP 分类、DestinationPolicy、HostResolver 端口
│   ├── content.rs               # Content-Type 白名单与字节签名
│   ├── fetch.rs                 # HTTP/HTTPS 客户端、重定向、限额、超时、取消
│   ├── store.rs                 # staging/ready 资产夹具与 RightsRecord
│   ├── sha256.rs                # 流式 SHA-256
│   └── error.rs                 # 结构化错误码/阶段/可重试性/建议
├── tests/                       # 40 个测试（见下）
├── tools/                       # 样本、测试证书生成与 fixture 校验脚本
├── fixtures/                    # 合成样本、manifest.json、测试专用 CA/服务器证书
└── evidence/                    # 实际命令输出
```

`Cargo.toml` 自带空 `[workspace]`，因此不会改动共享的 `experiments/Cargo.toml`/`Cargo.lock`；构建产物在 `experiments/g_link/target/`（已由仓库 `.gitignore` 忽略）。

## 测试分组

| 文件 | 数量 | 内容 |
|---|---:|---|
| `tests/unit_link.rs` | 10 | SHA-256 向量、URL 解析/脱敏/指纹、重定向解析、IP 分类、策略、内容嗅探、权利默认值 |
| `tests/fetch_http_content.rs` | 8 | 成功下载与哈希/权利、7 种允许媒体、chunked/close-delimited、HTML/HLS/伪造类型/压缩/缺失类型、HTTP 状态 |
| `tests/fetch_http_security.rs` | 11 | scheme/userinfo、授权确认、SSRF 地址矩阵、DNS rebinding、同源/跨域重定向、循环、签名脱敏、响应头超限、DNS 无记录 |
| `tests/fetch_http_limits.rs` | 7 | Content-Length/流式字节上限、边界值、慢响应超时、总 deadline、取消与 staging 清理 |
| `tests/fetch_https.rs` | 4 | 测试根 HTTPS 成功、无信任根 fail-closed、主机名不匹配拒绝、错误根证书拒绝 |

测试仅在 `127.0.0.1` 绑定临时端口；DNS 由测试注入的 `FakeResolver` 提供，不解析真实域名，不访问外网。

## 依赖与许可

直接依赖仅 `rustls 0.23.46`（`default-features = false`，启用 `std`/`ring`/`tls12`），版本锁定在 `Cargo.lock`。传递依赖与许可（来自 `cargo tree` 元数据）：

| crate | 版本 | 许可 |
|---|---|---|
| rustls | 0.23.46 | Apache-2.0 OR ISC OR MIT |
| ring | 0.17.14 | Apache-2.0 AND ISC |
| rustls-webpki | 0.103.16 | ISC |
| rustls-pki-types | 1.16.0 | MIT OR Apache-2.0 |
| subtle | 2.6.1 | BSD-3-Clause |
| zeroize | 1.9.2 | Apache-2.0 OR MIT |
| once_cell | 1.21.4 | MIT OR Apache-2.0 |
| untrusted | 0.9.0 | ISC |
| getrandom | 0.2.17 | MIT OR Apache-2.0 |
| cfg-if | 1.0.5 | MIT OR Apache-2.0 |
| cc / find-msvc-tools / shlex | 1.14.0 / 0.1.18 / 2.0.1 | MIT OR Apache-2.0（仅构建） |

测试证书生成脚本与 fixture 校验脚本只用 Node 内置模块（Node 24）。没有 openSSL 二进制依赖。新增依赖属于供应链变化；生产采用前仍需按开发规范完成 SBOM/许可评审，本实验不代替该流程。

## 测试专用证书

`fixtures/tls/` 下的 CA、服务器证书与私钥是**测试数据，不是秘密**，只用于本地 `files.test` loopback 夹具，绝不能加入系统或生产信任库。它们由 `tools/generate_test_tls.mjs` 用 `node:crypto` + 最小 DER 编码器生成：

- CA：`CN=autov-glink-test-ca`，CA=true，keyCertSign/cRLSign。
- 服务器：`CN=autov-glink-test`，SAN `files.test`、`localhost`、`127.0.0.1`，有效期至 2036-01-01。
- 客户端通过 `LinkImporter::with_root_certificates` 显式传入 `ca.der`；未配置信任根时 HTTPS 直接失败，不加载系统根证书。

## 固定夹具参数（仅夹具值，不是产品默认）

`FetchLimits::fixture()`：`max_url_bytes=2048`、`max_redirects=3`、`max_bytes=4096`、`max_header_bytes=8192`、`connect_timeout=500 ms`、`io_idle_timeout=300 ms`、`request_deadline=4 s`。用例在需要时显式覆盖这些值。

`DestinationPolicy::FixtureLoopback { allowed_hosts }` 只允许名单内测试主机使用本机 loopback；其他场景使用 `PublicOnly`。该策略仅存在于实验 crate，产品不得启用。

## 命令

```powershell
# 离线构建与测试（本实验为独立 workspace）
cargo test --offline --manifest-path experiments/g_link/Cargo.toml

# 质量门禁
cargo fmt --manifest-path experiments/g_link/Cargo.toml --all -- --check
cargo clippy --offline --manifest-path experiments/g_link/Cargo.toml --all-targets -- -D warnings

# fixture 清单与 TLS 链校验（Node 内置 crypto，无外网）
node experiments/g_link/tools/verify_fixtures.mjs

# 实验隔离检查（生产 manifest 不得引用实验包/路径）
node experiments/tools/check-boundary.mjs
```

重新生成样本或测试证书（会覆盖 fixtures 中对应文件）：

```powershell
node experiments/g_link/tools/generate_samples.mjs
node experiments/g_link/tools/generate_test_tls.mjs
```

## 未验证项（不能由本夹具宣称）

- 真实公网授权测试源下载与实际连接审计（本任务禁止外网请求）。
- OS 真实 DNS 解析、系统 hosts、代理/HTTP(S)_PROXY 绕过防护；本夹具使用注入 resolver 并直连。
- 系统/平台信任库、证书吊销/OCSP、HTTP/2/HTTP/3、真实 IPv6 连接。
- 压缩响应解码后的字节限额：当前直接拒绝 `Content-Encoding`/非 chunked `Transfer-Encoding`。
- 媒体完整解码/探测（B02/G02）、恶意文件扫描；本切片只做字节签名与声明类型交叉校验。
- 速率/并发限制、重试/退避/幂等、Range/断点续传、Job 取消与提交竞争、生产 `source.fetch`/Asset/DB/UoW 集成。
- 路径中嵌入凭据的日志脱敏（日志显示脱敏后的 path，仅 query 整体移除）。
