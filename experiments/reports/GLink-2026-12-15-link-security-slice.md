# GLink 初始切片报告：授权直链安全与失败语义（隔离夹具）

- 实验：GLink — 授权直链安全初始切片
- 状态：in_progress（GLink 整体未通过；build-base-v092#1.7 不勾选）
- 对应任务：`build-base-v092#1.7`（未完成）
- 计划与预登记阈值：`experiments/plans/GLink.md`（未修改）
- 日期/时区：2026-12-16（UTC+08:00）；报告文件名沿用任务指定的 `2026-12-15`
- 执行者：`glink-security`（子代理）
- 交付代码：`experiments/g_link/`
- 证据输出：`experiments/g_link/evidence/`

## 1. 目标与假设

在不访问外网、不修改共享文件的前提下，用隔离本地 loopback HTTP/HTTPS 服务验证 GLink 计划中的安全失败语义：允许/拒绝的 scheme 与文件类型、字节限额、慢响应/超时/取消、签名 URL 脱敏、DNS/IP/重定向与 SSRF 防护、超限输入，以及任何失败都不得登记 ready 资产。

实现是独立的 `autov-glink-security` Rust crate（标准库 + `rustls`，手写最小 HTTP/1.1 客户端），不是正式 `source.fetch`/导入实现。夹具专用 `DestinationPolicy::FixtureLoopback` 仅允许指定测试主机使用本机 loopback，与 `PublicOnly` 分离；测试同时证明 `PublicOnly` 拒绝 loopback/私网/元数据，且夹具模式仍拒绝私网、链路本地、元数据与 IPv4 映射环回。**本报告不构成生产 SSRF 安全结论。**

## 2. 环境与版本

- 操作系统/架构：Windows 11 家庭版中文版（10.0.26300），x86_64。
- CPU/RAM：Intel Core Ultra 9 275HX；31.4 GB RAM。
- 工具链：`rustc 1.100.1` / `cargo 1.100.1`（stable-x86_64-pc-windows-msvc）、`rustfmt 1.11.0`、`clippy 0.1.100`；`node v24.13.0`；PowerShell 5.1 / .NET Framework 4.8；系统无 `openssl` 可执行文件。
- 仓库基线：执行时 `HEAD` 为 `4e3a0e5`；工作树含其他实验的未提交改动。本任务未 commit/push，未修改 `experiments/Cargo.toml`、`experiments/Cargo.lock`、`experiments/registry.yaml`、OpenSpec 或生产文件。
- 候选实现/依赖：`rustls 0.23.46`（`default-features = false`，features `std`/`ring`/`tls12`）；独立 `experiments/g_link/Cargo.lock` 锁定 25 个包。传递依赖见第 7 节。
- 网络/隔离条件：仅绑定并连接 `127.0.0.1` 临时端口；DNS 由测试注入的 `FakeResolver` 提供（不解析真实域名）；cargo 使用 `--offline` 与本地缓存；未设置代理、未使用任何外部服务或付费服务。HTTPS 使用测试专用自签 CA 与证书，不加载系统信任库。

## 3. 输入与 Fixture

### 3.1 合成内容样本（`experiments/g_link/fixtures/manifest.json`）

| Fixture | 字节 | SHA-256 | 声明 Content-Type | 预期结果 |
|---|---:|---|---|---|
| `samples/pixel.png` | 70 | `c414cd0e204de974f73753c7e28d7638e7b3691bb8b1a2bab6b25bb7fed7ce77` | image/png | allowed（真实 1x1 PNG） |
| `samples/photo.jpg` | 14 | `0936618c04c6c867c2b88b42599f873be1586da262bb2afaf127849fd5f873fe` | image/jpeg | allowed（JPEG SOI/EOI 存根） |
| `samples/clip.mp4` | 28 | `eca37c7c34a073810c6a56f60a5c2f441296baeec0c500ed6c05e3b67e4c3a70` | video/mp4 | allowed（ftyp 存根） |
| `samples/tone.wav` | 52 | `125f39eda3fea4265c129447c18ea5a89ed7302255c7a33ef104393c1f716873` | audio/wav | allowed（最小 RIFF/WAVE） |
| `samples/tone.mp3` | 18 | `4d6cf255f5f1cdc0fff699a1cc9aa4ac81d44776d7fb35d5aa38e83c6ce64725` | audio/mpeg | allowed（ID3 存根） |
| `samples/subs.vtt` | 44 | `f593e68d8f2573f99094949aff28f1e4c18e61b261a5d7b044767dd9dbdc3d9c` | text/vtt | allowed |
| `samples/subs.srt` | 38 | `3e37ae378cee33ee8fd621a903e0f57f6b03e6282065e3785cb5740268a33bc4` | application/x-subrip | allowed |
| `samples/login.html` | 106 | `bf8b075d34468e657b9bd31b49b8f4af619c474146df45c8de7c2ca9d9e52097` | text/html | unsupported_source |
| `samples/playlist.m3u8` | 85 | `76f2a0accaee927fb5586466a2136f1c7c8b628f2063d738f992286dceb14945` | application/vnd.apple.mpegurl | unsupported_source |
| `samples/archive.zip` | 12 | `0d764bdad74e3f2f0a0a08feb7cc072d38ea024a7cd9e6a8a7928b877c33f5f8` | application/zip | unsupported_content_type |
| `samples/unknown.bin` | 10 | `1f825aa2f0020ef7cf91dfa30da4668d791c5d4824fc8e41354b89ec05795ab3` | application/octet-stream | unsupported_content_type |

样本由 `tools/generate_samples.mjs` 本地生成；无下载、无第三方素材。JPEG/MP4/MP3 是签名级存根而非可解码媒体，本切片只验证声明类型与字节签名，不替代 G02/B02 的媒体探测。

### 3.2 测试 TLS 证书（`fixtures/tls/`，仅测试数据，不是秘密）

| 文件 | 字节 | SHA-256 | 用途 |
|---|---:|---|---|
| `tls/ca.der` | 734 | `f3b452725beab66d9e6683e00333a3f88aabe712124b33e47a960252e9a6b7d3` | 测试 CA（CA=true，keyCertSign/cRLSign） |
| `tls/server.der` | 789 | `1821bbe6fd1e524182c22bfd4b216783f7d9df820e7c64de73fac70e5ecfe2ac` | 服务器证书，SAN `files.test`、`localhost`、`127.0.0.1`，有效期至 2036-01-01 |
| `tls/server.key.der` | 1218 | `86b7d3929232d93109e44f35c4508c2179726b3db8be149845653044becd9e08` | 测试用 PKCS#8 私钥；绝不加入系统/生产信任库 |

`tools/generate_test_tls.mjs` 用 Node 内置 `node:crypto` 与最小 DER 编码器生成并自检；客户端通过 `with_root_certificates(&[ca.der])` 显式信任，未配置时 HTTPS fail-closed。`node tools/verify_fixtures.mjs` 已校验证书链、`files.test` 覆盖与 `other.test` 未覆盖。

### 3.3 夹具限额（`FetchLimits::fixture()`，不是产品默认值）

`max_url_bytes=2048`、`max_redirects=3`、`max_bytes=4096`、`max_header_bytes=8192`、`connect_timeout=500 ms`、`io_idle_timeout=300 ms`、`request_deadline=4 s`。超限/超时用例在测试中显式覆盖部分值；产品默认值未冻结、未宣称。

## 4. 预登记阈值与结果

| 计划门槛 | 实际结果（证据） | 判定 |
|---|---|---|
| 成功路径：实际字节 hash 与内容类型校验一致；登记 RightsRecord；未知商用/分发保持 unknown | HTTP 与 HTTPS 成功下载均核对 SHA-256、字节数、媒体类型；`RightsRecord` access/use=DeclaredByUser，commercial/distribution/attribution=Unknown；ready 文件字节与源一致；`tests/fetch_http_content.rs`、`tests/fetch_https.rs` | 夹具层通过；生产 SourceAsset/ImportReport 持久化 `not_run` |
| 范围：只接受 HTTP/HTTPS；userinfo/非网络协议拒绝；HTML 登录页/网页/HLS 返回 unsupported_source；不自动发现/不登录 | URL 单测与安全用例覆盖 `file/ftp/ws/gopher/javascript/data`、userinfo、localhost/数字 TLD；HTML 登录页与 HLS 返回 `unsupported_source`；无自动发现/登录逻辑 | 通过 |
| SSRF/网络：私网/环回/链路本地/保留/元数据、IPv4 映射 IPv6、未授权重定向、DNS rebinding/TOCTOU、跨 origin 凭据 | 单测覆盖 45 个地址分类；用例验证 loopback/private/link-local/metadata/mapped/混合解析被拒，DNS 每跳只解析一次且连接固定到已校验 IP，未授权跨 origin 重定向不接触目标，已授权跨 origin 不转发旧 query/Authorization/Cookie；`tests/fetch_http_security.rs`、`tests/unit_link.rs` | 夹具层通过（注入 resolver 与直连 loopback）；真实 OS 解析/代理 `not_run` |
| 限额/失败：超限、取消、超时、错误类型、下载失败均不登记 ready 资产；临时清理；重试受限且不重复副作用 | 7 项限额/取消/超时用例 + 内容/安全失败用例均断言 `ready_assets=0` 且 staging 为空；`Content-Length` 超限 fail-closed，chunked/close-delimited 按实际流式字节计数；边界值精确通过、+1 失败；取消与超时在 1.5 s 内返回且无残留 | 限额/清理/超时/取消失败语义通过；重试/退避/幂等 `not_run`（未实现） |
| 权限/授权：下载前有用途与访问/使用权确认；网络访问授权；默认仅公网目标；不借用本地模型白名单 | 未确认 access/use 或 origin 未授权时在 DNS/连接前拒绝；`PublicOnly` 默认策略与 `FixtureLoopback` 显式分离；夹具策略未包含模型端点白名单 | 夹具层通过；生产 Policy 接线 `not_run` |
| 脱敏：签名 URL、查询参数、凭据不进入普通日志/错误；必要完整地址用受控秘密引用与固定指纹 | 事件/错误/资产只保存 `RedactedUrl`（query 整体替换为 `?<redacted>`）与 SHA-256 指纹；用例断言日志、错误 Display/Debug、失败事件均不含 token/签名参数名/值；原始签名 query 仅到达原授权 origin | 日志/错误/事件层通过；MCP/知识索引链路不在本 crate，`not_run` |
| 作用域：导入成功不创建项目/Revision/Analysis/Job；只有后续显式采用才改变创作 | crate 不提供 Project/Revision/Job/Analysis 写入口，仅测试用 AssetStore（staging + ready 目录与内存列表）；用例确认成功只新增 ready 资产 | 夹具层通过；生产 DB/UoW 集成 `not_run` |
| 计划退出条件：完成隔离可控来源成功路径与安全拒绝矩阵；测试不开放生产内网规则 | 本地 HTTP+HTTPS 成功路径 + 拒绝矩阵完成；夹具策略与生产 `PublicOnly` 分离并有反向测试 | 隔离切片通过；真实公网授权固定测试源 `not_run`，GLink 整体保持 in_progress |

## 5. 执行命令与实际轨迹

以下命令在 `E:\projects\autov` 执行，实际输出保存在 `experiments/g_link/evidence/`。

```text
命令：cargo fmt --manifest-path experiments/g_link/Cargo.toml --all -- --check
结果：exit 0；无输出（evidence/cargo-fmt-check.txt 为空文件表示通过）

命令：cargo clippy --offline --manifest-path experiments/g_link/Cargo.toml --all-targets -- -D warnings
结果：exit 0；Finished `dev` profile [unoptimized + debuginfo] target(s)

命令：cargo test --offline --manifest-path experiments/g_link/Cargo.toml
结果（evidence/cargo-test.txt）：
  unittests src/lib.rs: 0 passed
  tests/fetch_http_content.rs: 8 passed; 0 failed
  tests/fetch_http_limits.rs: 7 passed; 0 failed
  tests/fetch_http_security.rs: 11 passed; 0 failed
  tests/fetch_https.rs: 4 passed; 0 failed
  tests/unit_link.rs: 10 passed; 0 failed
  doc-tests: 0 passed
  合计 40 passed; 0 failed; 0 ignored；exit 0

命令：node experiments/g_link/tools/verify_fixtures.mjs
结果：exit 0；11 个样本 hash/字节全部一致；
  tls chainValid=true coversFilesTest=true coversOtherTest=false；
  fixture verification passed (11 samples + TLS chain)

命令：node experiments/tools/check-boundary.mjs
结果：exit 0；Production manifests checked: 0；
  实验包列表包含 autov-glink-security；Experiment isolation check passed（空集检查为 vacuous）

稳定性复跑：对 `fetch_http_limits` 与 `fetch_http_security`（对时序最敏感的两组）连续重复 3 次，3/3 通过。
```

说明：该 crate 自带空 `[workspace]`，因此 `experiments/Cargo.toml` 的现有 workspace 命令不会包含它；必须使用上面的 `--manifest-path experiments/g_link/Cargo.toml`。这是为遵守“不修改共享文件”而采用的隔离方式。

## 6. 失败、异常与未测项

### 6.1 开发期间实际失败与修复（保留记录）

| 项 | 现象 | 根因与处置 | 复验 |
|---|---|---|---|
| 慢 drip deadline 用例 | 首次测试 1 failed：期望 stage `response_body`，实际 `response_headers` | `Framing::Length` 路径未在流式读取前设置 reader stage；在进入 body 读取前统一设置 `Stage::ResponseBody` | 重跑通过 |
| 重定向 SSRF 用例 | 期望 `AddressNotAllowed`，实际 `UnauthorizedRedirectOrigin` | 测试未把重定向目标 origin 加入授权集合，先命中跨 origin 授权门；测试显式批准目标 origin 后由每跳地址策略拒绝 | 重跑通过 |
| IPv4 映射环回 | 夹具策略接受了 `::ffff:127.0.0.1` | 夹具 loopback 规则只应允许原生 loopback；改为仅接受 `127.0.0.1`/`::1`，映射地址仍按内嵌 IPv4 分类并拒绝 | 重跑通过 |
| URL 反斜杠单测 | 期望 `MissingScheme`，实际 `Backslash` | 实现按设计先拒绝反斜杠；修正测试期望为 `Backslash` | 重跑通过 |
| Clippy `-D warnings` | `large_enum_variant`、`manual_pattern_char_comparison`、测试中 `io_other_error` | `Conn::Tls` 装箱；`find(['/', '?', '#'])`；改用 `io::Error::other` | 重跑 clippy 通过 |
| 测试证书生成工具 | 用 PowerShell 5.1 `RSACng` 导出 PKCS#8 失败；系统无 openssl | 改用 Node `crypto` 生成 RSA 密钥与 X.509 DER（CA+服务器证书），并自检链与 SAN | `verify_fixtures.mjs` 通过 |

早期工具脚本自身还修正过 WAV 缓冲区偏移与证书 KeyUsage BIT STRING 未用位数编码；修正后生成的 fixture 已通过校验。上述均为实验代码/工具问题，未触及生产。

### 6.2 未运行项（保持 `not_run`）

| 项 | 原因/边界 | 状态 |
|---|---|---|
| 真实公网授权固定测试源下载与实际连接审计 | 任务明确禁止外部网络请求；本环境仅允许 loopback | not_run |
| OS 真实 DNS A/AAAA 解析、hosts、代理/`HTTP(S)_PROXY` 绕过防护 | 夹具使用注入 resolver 并直连；未验证系统网络栈/代理 | not_run |
| 生产/平台信任库、证书吊销/OCSP、HTTP/2/3、真实 IPv6 连接 | 仅验证显式测试 CA 下的 TLS HTTP/1.1 over loopback IPv4（未记录协商的 TLS 版本） | not_run |
| 解压后字节限额 | 压缩响应（`Content-Encoding`/非 chunked `Transfer-Encoding`）当前直接拒绝，未实现/未验证解码后限额 | not_run |
| B02/G02 媒体完整解码/探测、恶意文件扫描 | 仅做字节签名与声明 Content-Type 交叉校验；JPEG/MP4/MP3 为签名存根 | not_run |
| 生产 Asset/ImportSession/RightsRecord/ImportReport 持久化与事务 | 本切片是内存注册 + 临时目录夹具；无 SQLite/UoW 集成 | not_run |
| 速率/并发限制、重试/退避/幂等、Range/断点续传、Job 取消与最终提交竞争 | 未实现；仅 cooperative cancellation 与 deadline/timeout | not_run |
| 签名 URL 经 MCP 回显/知识索引链路脱敏 | crate 仅验证日志/错误/事件/资产脱敏；MCP/知识组件不在本切片 | not_run |

## 7. 许可、安全与隐私

- 依赖许可（来自 `cargo tree` 元数据）：`rustls 0.23.46` Apache-2.0 OR ISC OR MIT；`ring 0.17.14` Apache-2.0 AND ISC；`rustls-webpki 0.103.16` ISC；`rustls-pki-types 1.16.0` MIT OR Apache-2.0；`subtle 2.6.1` BSD-3-Clause；`zeroize 1.9.2` Apache-2.0 OR MIT；`once_cell 1.21.4` MIT OR Apache-2.0；`untrusted 0.9.0` ISC；`getrandom 0.2.17`、`cfg-if 1.0.5`、`cc 1.14.0`、`find-msvc-tools 0.1.18`、`shlex 2.0.1` MIT OR Apache-2.0。Node 脚本只使用内置模块。以上均为宽松许可组合，但本实验不代替生产 SBOM/法务评审；新增依赖的生产采用需按开发规范评估与记录。
- 安全隔离/权限：所有监听与连接均限定在 `127.0.0.1` 临时端口；测试不开放生产内网/私网规则。`FixtureLoopback` 只存在于实验 crate，测试证明 `PublicOnly` 拒绝 loopback/private/metadata，且夹具模式仍拒绝 private/link-local/metadata/mapped loopback。未触达真实用户数据、真实素材、密钥或外部服务。
- 密钥与日志脱敏：测试私钥仅用于本地 fixture，文件内注明非秘密、不得加入系统信任库；日志/错误/事件仅含脱敏 URL 与 SHA-256 指纹；查询串（含 token、X-Amz-Signature）不出现在事件、错误 Display/Debug、资产元数据中。已知限制：日志会显示 URL path，若未来来源把凭据嵌入 path，需要额外脱敏或仅记录秘密引用。
- 数据来源与授权：全部素材为本地合成 fixture；无外网下载、无第三方内容、无付费服务。

## 8. 结论与下一步

### 结论

- 隔离夹具切片通过：40 个自动化测试、fmt、clippy、fixture 校验与实验隔离检查全部成功。
- **GLink 整体保持 in_progress，build-base-v092#1.7 不勾选。** 未完成真实公网授权固定测试源、生产 `source.fetch`/Policy/Asset/DB 集成、Job 级取消/提交竞争与重试/幂等验证。
- 本夹具证明的是注入 resolver + 直连 loopback 下的验证逻辑与失败语义，**不能据此宣称生产 SSRF 安全**；生产实现必须保证“校验所用解析结果就是连接所用 IP”、处理系统代理、平台信任库与解压后限额，并补齐 GLink 计划的其余门槛。

### 安全缺口与限制（须由后续任务关闭）

1. 仅验证注入解析器与直连 loopback；未对接真实 OS resolver/代理。若生产走系统代理或重新解析，TOCTOU/SSRF 防护可能失效。
2. HTTPS 仅验证显式测试 CA；未验证平台信任库、吊销、HSTS/HTTPS 升级、HTTP/2/3、IPv6 实际连接与 IP-literal 证书场景。
3. 压缩响应被拒绝而非解码后限流；`Content-Length` 被用作超限 fail-closed 提前拒绝（实际流式字节限制覆盖 chunked/close-delimited）；未验证恶意分块/超长头的完整边界矩阵。
4. 内容校验为字节签名级，不包含完整媒体解析、解码器安全或恶意文件扫描。
5. 无速率/并发限制、重试/退避/幂等、Range/断点续传；取消与提交竞争只做了提交前检查，未建模 Job lease/epoch 裁定。
6. 日志只脱敏 query；path 内嵌凭据需另处理；未验证 MCP/知识索引等下游回显。
7. 本切片未接触生产导入/资产/权利持久化，也未验证成功导入不创建项目/Revision 的真实 DB 行为（仅从 crate 接口上不存在这些写入面）。

### 需要 ADR/设计修订的事项

无架构/契约/范围变更。`rustls`/`ring` 仅用于实验 crate；若生产采用 TLS 客户端与证书策略，需按开发规范完成依赖/SBOM/安全评审及必要 ADR。

### 架构漂移自查（开发规范第 11 节）

1. 架构偏移：无。仅在 `experiments/g_link/` 新增隔离实验 crate；未新增生产层级、组件、Runtime、数据库或服务。
2. 职责越界：无。夹具不参与生产 Policy/Job/Worker/UI；未修改核心或共享契约。
3. 状态双写：无生产状态写入。测试用 `AssetStore` 仅操作临时目录与内存列表；不访问其他组件私有表。
4. 循环/反向依赖：无。独立 workspace，生产 manifest 与实验包互不引用；boundary 检查通过。
5. 重复实现：实验内实现仅用于验证语义，不作为生产第二实现；生产落地时应评审复用，不应直接复制为旁路。
6. 过度设计：无框架与通用抽象；使用标准库 + rustls + 最小 HTTP/1.1 实现与测试专用 server。
7. 技术路线变化：实验引入 `rustls`/`ring` 并锁定版本与许可；未将其标为生产选定路线，生产采用需评审/ADR。
8. 边界与证据：未改 Base/S/D/G/P1 范围或门禁；未勾选 OpenSpec 任务、未改 registry；证据输出与代码位于实验区。

### 任务结束报告

- 实现内容：隔离 GLink 安全夹具（URL/策略/内容/流式抓取/资产存储/脱敏事件）、40 个测试、本地 HTTP/HTTPS 测试服务、合成样本与测试证书、fixture 校验脚本、证据输出。
- 涉及模块：`experiments/g_link/`（独立 crate，不进入生产 workspace）；报告 `experiments/reports/GLink-2026-12-15-link-security-slice.md`。
- 架构影响：无生产架构影响；新增实验依赖 rustls/ring 仅在实验区，需生产采用时另行评审。
- 测试与检查：
  - 命令：见第 5 节（fmt、clippy、cargo test、fixture verify、boundary check）
  - 结果：全部 exit 0；40 passed / 0 failed；时序敏感两组复跑 3/3 通过。
  - 未运行项：见 6.2（真实公网源、OS DNS/代理、平台 TLS/吊销/HTTP2/IPv6、解压限额、媒体完整探测、生产持久化、重试/并发/取消提交竞争、MCP/知识脱敏链路）。
- 实际验收证据：`experiments/g_link/evidence/cargo-test.txt`、`cargo-clippy.txt`、`cargo-fmt-check.txt`、`fixture-verify.txt`、`boundary-check.txt`；fixture 哈希见第 3 节与 `fixtures/manifest.json`。
- 遗留问题：见安全缺口；未更新 registry/plan/任务状态（按任务约束不修改共享文件/不勾选任务）。
- 阻塞事项（整体 GLink 层面）：
  - 问题：真实公网授权固定测试源与真实连接审计需要外部网络授权，本任务禁止外网请求；生产 `source.fetch`/Policy/Asset 持久化尚不存在于 S0 仓库。
  - 影响范围：GLink 整体通过判定、build-base-v092#1.7、Base B02 直链能力完成声明。
  - 已保留成果：本隔离夹具、测试、fixture、证据与本报告，可在禁止外网条件下复现。
  - 继续实施条件：获得授权与固定可控公网测试源（记录来源/权限），并在生产核心实现/冻结 `source.fetch` 契约后，将 resolver/连接绑定、代理与信任库策略、解压限额和 Job 取消/提交协议接入并重新执行 GLink 验收。
