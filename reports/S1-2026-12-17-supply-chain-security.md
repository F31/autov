# S1 证据：供应链与安全 CI 基线

> 日期：2026-12-17（UTC+08:00）  
> 范围：S1 任务 3.9 的依赖漏洞、许可证/SBOM、密钥与令牌扫描、敏感地址与调试残留、外部进程参数化检查。  
> 结论：已建立锁定依赖图的漏洞审计、SPDX 许可证检查、CycloneDX SBOM 校验、提交内容安全扫描和 CI workflow；本地注入测试密钥、已知漏洞依赖与不允许许可证时检查均失败。任务 3.9 已按本地可验证项勾选；GitHub 托管 runner 未在本机执行。

## 实现

- **安全策略**
  - 新增 [supply-chain-policy.json](../docs/security/supply-chain-policy.json)：
    - 允许许可证：MIT、Apache-2.0、Apache-2.0 WITH LLVM-exception、ISC、Unicode-3.0、Unlicense、Zlib、BSD-3-Clause、0BSD；
    - 漏洞工具：`cargo-audit` 0.23.0；
    - SBOM 路径：`reports/sbom.cdx.json`；
    - 调试输出例外：`apps/autov-app/src/service.rs` 的 Host 失败日志，附原因。
- **许可证与 SBOM**
  - 新增 [check-supply-chain.mjs](../tests/security/check-supply-chain.mjs)：
    - 从 `cargo metadata --locked` 读取 123 个包；
    - 支持 SPDX `OR`/`AND`/`WITH`/括号与 Cargo 历史 `/` 写法；
    - 拒绝缺失、非法或不允许的许可证；
    - 生成并核对 CycloneDX 1.5 SBOM；
    - `--write-sbom` 显式更新，默认检查要求 SBOM 与锁文件一致；
    - 自带允许、拒绝与非法表达式 fixture。
  - 新增 [SBOM](../reports/sbom.cdx.json)，当前覆盖 123 个包。
- **漏洞审计**
  - 本地安装并固定 `cargo-audit` 0.23.0；当前 `Cargo.lock` 审计通过。
  - Security workflow 执行 `cargo audit --deny warnings`，同时拒绝漏洞、警告、unsafe/unmaintained/yanked 状态。
- **提交内容安全扫描**
  - 新增 [check-security.mjs](../tests/security/check-security.mjs)：
    - 扫描 452 个 Git 跟踪/未跟踪文本文件；
    - 检测私钥块、AWS/GitHub/Slack/Google/Stripe 令牌、JWT、Bearer 令牌与凭据赋值；
    - 在 79 个生产 Rust 文件中去除 `#[cfg(test)]` 测试项后，检查 URL 凭据、私有 IPv4/IPv6 地址、调试宏/调试输出、TODO/FIXME/HACK 等残留；
    - 检查外部进程是否使用 shell 可执行文件、含空白的命令字符串或 `-c`/`/c` shell 参数；
    - 调试输出例外仅允许显式登记的 Host 运维日志和 CLI 二进制。
  - 自检覆盖测试密钥、URL 凭据、私有地址、调试残留与 shell 调用 fixture。
- **CI**
  - 新增 [security workflow](../.github/workflows/security.yml)：
    - 供应链 job：许可证/SBOM 自检与检查、安装固定版本 cargo-audit、漏洞审计、上传 SBOM artifact；
    - security-scan job：密钥/敏感地址/调试残留/外部进程参数化自检与扫描。
  - README 增加本地命令与安全策略/工作流链接。

## 注入验证

- **测试密钥**：临时加入包含伪造 AWS key 的文件，`check-security.mjs` 返回失败并报告 `aws-access-key`；临时文件随后删除。
- **已知漏洞依赖**：临时 Cargo 项目依赖 `time =0.1.45`，`cargo audit --file Cargo.lock --deny warnings` 报告 `RUSTSEC-2020-0071` 并返回失败；临时项目随后删除，未修改仓库锁文件。
- **不允许的许可证**：临时把 workspace license 改为 `GPL-3.0-only`，`check-supply-chain.mjs` 拒绝全部 workspace 包并返回失败；随后恢复为 `Apache-2.0`。
- **安全自检**：测试密钥、URL 凭据、私有 IP、调试残留、shell 调用 fixture 均被拒绝；参数向量调用不被误报。

## 验证

- `node tests/security/check-supply-chain.mjs --self-test`：通过。
- `node tests/security/check-supply-chain.mjs`：通过，123 个包、许可证允许、SBOM 当前。
- `node tests/security/check-security.mjs --self-test`：通过。
- `node tests/security/check-security.mjs`：通过，452 个文本文件、79 个生产 Rust 文件。
- `cargo audit --deny warnings`：通过，RustSec 1654 条 advisory 已加载，123 个依赖已扫描。
- `node tests/quality/check-rust-quality.mjs --self-test`：通过。
- 架构约束、文档链接与 OpenSpec 验证通过；文档链接 **615 links / 0 broken**，OpenSpec strict **8/8**。
- 本轮未修改 Rust 运行时；完整 Rust 测试沿用上一轮 **213 passed, 0 failed, 2 ignored**。

## 边界

- RustSec advisory 数据库在检查时联网获取，未提交本地漏洞数据库快照；离线审计需要预置 advisory DB。
- SBOM 从 Cargo metadata 生成，是 CycloneDX 依赖清单，不构成签名证明或法律结论。
- 许可证策略是工程允许清单，不是法律意见；未来新增许可证需要评审并更新策略或登记例外。
- 密钥扫描是正则/模式基线，不是完整熵扫描器；二进制文件和非文本大文件跳过。
- 调试输出检查以生产 Rust 和显式例外为边界；CLI 输出与 Host 的已验证失败诊断不被误判。
- 本环境没有 GitHub 托管 runner，未声称远程 security workflow 已运行。
