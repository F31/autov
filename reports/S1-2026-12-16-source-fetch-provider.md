# S1 证据：生产 `source.fetch` Provider

> 日期：2026-12-16（UTC+08:00）  
> 范围：S1 任务 4.4 的生产直链 Provider 层；后续的 OperationPlan、受控权限入口、SourceAsset/RightsRecord/ImportReport 与 Job 执行接线已由 [授权直链导入证据](S1-2026-12-16-authorized-direct-import.md) 补齐；真实公网验收已在退出 VPN/fake-IP 后通过。
> 结论：生产 Provider 已实现并装配进 Core Host 的 Provider 容器；传输层按 GLink 安全切片实现 PublicOnly、每跳 DNS/IP 校验与连接绑定、重定向 origin 限制、TLS 系统根、大小/超时/取消与失败清理。`https://httpbin.org/image/png` 的真实公网 DNS/TLS/下载已通过，GLink 隔离夹具 40 项通过，任务 4.4 按现有验证项勾选。

## 实现

- **生产模块**
  - 在 [providers/autov-providers/src/source_fetch](../providers/autov-providers/src/source_fetch) 建立私有的生产模块；算法来源于隔离 GLink 切片，但生产代码不引用 `experiments/`，也没有复制 GLink 的服务/夹具入口为产品 API。
  - 新增 `SafeSourceFetchProvider`，实现 [SourceFetchProvider](../contracts/autov-contracts/src/ports.rs)：
    - 调用合同 `SourceFetchRequest::validate` 后，再通过 GLink URL 解析规则失败关闭；
    - 使用操作系统 resolver 解析每一跳，校验全部地址；连接固定到已验证 IP，不再二次解析；
    - 默认 `PublicOnly`，拒绝 loopback、私有/link-local、metadata、IPv4-mapped IPv6 等非公网地址；
    - 仅允许初始 origin 及其重定向；跨 origin 重定向在授权目的地列表之外直接拒绝；
    - TLS 使用 `rustls`，生产构造从系统根证书存储加载信任锚；没有信任根时 HTTPS 失败关闭；SNI/证书校验使用目标主机名而不是已验证 IP；
    - 不读取或使用系统代理设置，避免代理绕过目的地校验；
    - 生产限额固定为 3 次重定向、16 KiB 响应头、5 s 连接超时、10 s IO 空闲超时、60 s 请求 deadline，请求体上限使用 `max_bytes`；
    - 下载只写 `destination_dir` 下的 staging/ready 布局；失败/取消/超限时不保留 staging 或 ready 文件；
    - 通过轮询桥接合同 `CancelToken` 到 GLink 取消标志，支持在响应体读取过程中取消。
- **Host 装配**
  - [autov-core-host.rs](../apps/autov-app/src/bin/autov-core-host.rs) 在启动时构造 `SafeSourceFetchProvider` 并放入 `Providers.source_fetch`；系统信任库不可用时记录警告并禁用该 Provider，不影响 Host 启动。
- 本切片交付时 Core 的 source.fetch 节点执行路径仍返回不可用；后续已由授权直链导入证据接通受控 OperationPlan/Job 路径。Provider 装配本身仍不等于完整导入。
- **权限边界**
- Provider 不验证 `ApprovalGrant`，但会要求请求中的访问/使用权确认与声明者，并把它们用于下载授权和 GLink RightsRecord；后续 Host/Plan/导入接线负责可信入口、Network grant 与 SourceAsset/RightsRecord/ImportReport 登记。
- 访问/使用权利与目的确认、Grant 与网络目的地批准在后续授权直链导入证据中实现；真实公网正向验收已通过，4.4 已按现有验证项勾选。

## 依赖与许可

- 新增直接生产依赖：
  - `rustls` 0.23.46（Apache-2.0 OR ISC OR MIT）
  - `rustls-native-certs` 0.8.5（Apache-2.0 OR ISC OR MIT）
- 关键传递依赖（`cargo metadata`）：
  - `ring` 0.17.14（Apache-2.0 AND ISC）
  - `rustls-webpki` 0.103.17（ISC）
  - `rustls-pki-types` 1.16.0（MIT OR Apache-2.0）
  - `zeroize` 1.9.2（Apache-2.0 OR MIT）
  - `subtle` 2.6.1（BSD-3-Clause）
  - `untrusted` 0.9.0（ISC）
  - Windows 平台 `schannel` 0.1.31（MIT）
- 上述许可证为宽松许可，未引入 GPL 依赖。`rustls` 版本与 GLink 切片一致；`cargo audit`/漏洞库扫描与完整 SBOM 门禁已由 [供应链与安全证据](S1-2026-12-17-supply-chain-security.md) 补齐。
- `Cargo.lock` 已更新，新增依赖由 Cargo 锁定。

## 验证

- `cargo test -p autov-providers`：**23 unit tests passed**；同 crate 的媒体/渲染测试继续通过；
- `cargo test -p autov-providers --test public_source -- --ignored --nocapture`：真实公网 Provider 下载通过；
- 新增源代码级测试覆盖：
  - 真实 loopback HTTP 下载、内容类型识别、SHA-256、ready 文件与 staging 清理；
  - 系统信任库可构造生产 Provider；
  - PublicOnly 拒绝 loopback/私有/link-local/metadata/IPv6/映射地址，以及解析结果中混入非公网地址；
  - HTTPS 无信任根失败关闭；
  - 跨 origin 重定向拒绝且不留下 staging/ready；
  - 超过 `max_bytes` 不留下 staging/ready；
  - 预取消与响应体进行中的取消；
  - 未确认访问/使用权时拒绝下载；结果 URL 查询串脱敏；合同 origin 辅助函数与 Provider 解析一致；
  - GLink 测试夹具的 loopback 策略只在 `cfg(test)` 中存在，生产 Provider 构造固定使用 PublicOnly。
- `cargo test --workspace`（真实 FFmpeg/font 环境，`CARGO_BUILD_JOBS=1`）：**146 passed, 0 failed, 2 ignored**（ignored 为 opt-in 公网验收测试；含后续授权直链导入测试）；包含 Host E2E 真实启动与既有基础测试；
- `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`：通过；
- OpenSpec `validate --all --strict`：8/8；架构依赖检查 6 package；实验边界检查通过；Markdown 链接检查 362 links / 0 broken；`git diff --check` 通过。

## 后续改进与未运行项

- **真实公网正向测试已通过（2026-12-16）**：退出 VPN/fake-IP 后，系统 DNS 返回真实 A/AAAA 地址，`https://httpbin.org/image/png` 经生产 Provider 下载为 `image/png`、8090 bytes、SHA-256 `541a1ef5373be3dc49fc542fd9a65177b664aec01c8d8608f99e6ec95577d8c1`、0 次重定向；HostService Job 亦登记 Asset/ImportReport 与 Blob。
- **任务 4.4 已按现有验证项勾选**：GLink 隔离夹具 40 项通过，真实公网正向验收通过；OperationPlan、受控 CLI 权利确认、SourceAsset/RightsRecord/ImportReport 与 Job 登记已实现。桌面 UI、下载进度、速率/并发限制、独立秘密引用与完整公网失败矩阵仍属后续改进。
- GLink 隔离切片的 HTTPS/真实 loopback 测试仍是实验证据；生产环境的 TLS 系统根路径已由上述真实 HTTPS 验收覆盖。
- OS DNS 解析调用本身不可被合同取消令牌中断；请求 deadline 在解析返回后才进入 GLink 同步网络循环。慢 DNS 可能需要系统解析器自身的超时，后续应评估有界 resolver。
- 只允许当前 origin 的重定向；跨 origin 重定向的单独批准模型尚未实现，因此当前采取更窄的拒绝行为。
- 自有固定公网源、长期公网回归矩阵、SBOM/漏洞扫描、DNS rebinding 专项生产验证与 SOC/网络权限审计仍待执行。
