# 依赖归一化与减依赖执行记录（P0–P2.3）

- 日期：2027-01-01
- 范围：可复现组件清单（P0）、依赖预算门禁（P1）、`zip` deflate 归一（P2.1）、`sha2` 0.11 归一（P2.2）、Tauri 默认特性裁剪（P2.3）。
- 本记录不包含 P3（`lopdf`、Skia、桌面壳替换，需 ADR/批准）与 P4（完整第三方声明与法务决策）。
- 12.4 保持未勾选。

## 口径

- **Windows normal 预算**：`cargo tree --locked --target x86_64-pc-windows-msvc --edges normal`，按 `name@version` 去重，排除根工作区与桌面工作区成员（共 7 个 `autov-*`）。它接近实际 Windows 构建的启用依赖，但不等于发布物运行时组件全集。
- **SBOM / 组件清单**：根 `reports/sbom.cdx.json` 与桌面 `reports/sbom-desktop.cdx.json` 的并集，来自 `cargo metadata` 完整锁文件。它覆盖全平台、构建/测试/过程宏与可选依赖，是安全与许可的保守口径，因此数字大于 Windows normal。
- 两套口径不可混用；精确逐组件数据见 `reports/S1-2027-01-01-v096-security-12.4-third-party-license-inventory.json`。

## 结果总览

### A. Windows normal 依赖

| 指标 | P1 基线 | P2.1 后 | P2.2 后 | P2.3 后 | 累计变化 |
|---|---:|---:|---:|---:|---:|
| 根工作区包条目 | 104 | 101 | 95 | 95 | -9 |
| 根第三方包 | 98 | 95 | 89 | 89 | -9 |
| 根重复版本名 | 6 | 6 | 1 | 1 | -5 |
| 根额外版本条目 | 6 | 6 | 1 | 1 | -5 |
| 桌面包条目 | 268 | 265 | 259 | 255 | -13 |
| 桌面第三方包 | 261 | 258 | 252 | 248 | -13 |
| 桌面重复版本名 | 16 | 16 | 11 | 8 | -8 |
| 桌面额外版本条目 | 17 | 17 | 12 | 9 | -8 |

### B. SBOM / 组件清单

| 指标 | 起点 | P2.1 后 | P2.2 后 | P2.3 后 | 累计变化 |
|---|---:|---:|---:|---:|---:|
| 根 SBOM 组件 | 169 | 168 | 161 | 161 | -8 |
| 桌面 SBOM 组件 | 469 | 468 | 462 | 458 | -11 |
| 第三方组件（根+桌面去重） | 465 | 464 | 457 | 453 | -12 |
| 根 SBOM 第三方组件 | 163 | 162 | 155 | 155 | -8 |
| 桌面 SBOM 第三方组件 | 462 | 461 | 455 | 451 | -11 |
| 仅根 SBOM 出现的第三方组件 | 3 | 3 | 2 | 2 | -1 |
| MPL-2.0 已声明组件 | 5 | 5 | 5 | 5 | 0 |
| 缺完整第三方声明组件 | 460 | 459 | 452 | 448 | -12 |

当前仅根 SBOM 出现的第三方组件为 `cc@1.14.0`、`sqlite-wasm-rs@0.7.0`。MPL-2.0 集合未变化，仍为 `cssparser@0.38.0`、`cssparser-macros@0.7.1`、`dtoa-short@0.3.5`、`option-ext@0.2.0`、`selectors@0.41.0`。

### C. 桌面二进制（P2.3 的权衡）

| 状态 | `autov-desktop.exe` 大小 |
|---|---:|
| P2.3 前（默认 Tauri 特性，含 `compression`） | 24,067,584 字节 |
| P2.3 后（关闭 `compression`） | 24,946,688 字节 |
| 变化 | +879,104 字节（+3.65%） |

关闭 Tauri `compression` 后，嵌入的前端资源不再进行 brotli 压缩，因此二进制增大约 0.88 MB；代价换取 Windows normal 少 4 个第三方包、少 3 个重复版本白名单和更少的许可声明。若后续把二进制大小作为硬预算，应重新评估 `compression`；本次按“减少组件/许可面”优先保留该裁剪。

## 执行步骤

### P0 组件清单可复现

- 新增 `scripts/security/component-inventory.mjs`，作为组件清单的唯一生成器，读取两份 SBOM：
  - 以 `bom-ref`/`purl` 为身份；校验同一 SBOM 内 bom-ref 唯一、`bom-ref == purl == pkg:cargo/<name>@<version>`；
  - 校验同一组件在根/桌面 SBOM 中的许可证表达式一致；
  - 由 `cargo metadata --no-deps` 的工作区成员并集排除 7 个自有 crate，不按名字前缀猜测；
  - 校验分组计数、根/桌面归属计数、listed/missing 分区等不变量；
  - 支持 `--write` 与 `--check`。
- 重生成后清单 JSON 与既有提交逐字节一致；Markdown 仅生成器规范化换行差异。
- `.github/workflows/security.yml` 新增桌面许可/SBOM 检查与组件清单 `--check`。

### P1 依赖预算与重复版本门禁

- 新增 `docs/security/dependency-budget.json`：记录根/桌面第三方包上限及每个重复版本集合的 `reason`、`owner`、`recheck`。
- 新增 `tests/security/check-dependency-budget.mjs`（含 `--self-test`）：按 Windows normal 实测包数与重复集合，超出预算、未登记重复、版本集合变化、白名单过期都会失败。
- P1 基线为根第三方 98、桌面 261，22 条重复记录（根 6、桌面 16）；每步依赖变化后同步收紧预算，当前为根 89、桌面 248，重复记录根 1、桌面 8。

### P2.1 `zip` deflate 归一

- `Cargo.toml`：`zip` 由 `features = ["deflate"]` 改为 `["deflate-flate2"]`，去掉 `zopfli` 和 `zip` 侧的 `zlib-rs` 特性；`flate2` 的 `rust_backend`（`miniz_oxide`）由同图的 `lopdf` 默认特性提供。
- Windows normal 根与桌面各移除 `bumpalo@3.20.4`、`zlib-rs@0.6.10`、`zopfli@0.8.4`（3 个第三方包，均无新增）；预算根 98→95、桌面 261→258。
- `zlib-rs` 仍作为 `flate2` 的可选依赖出现在 Cargo.lock 与 SBOM 中，但不在 Windows normal 启用树；这是 SBOM 保守口径的预期结果。
- 回归：`document_content` 21 passed（0.47s），根/桌面 `--locked` 检查通过。
- 该组合依赖 `lopdf` 提供 `flate2` 的 `rust_backend`；如果 `lopdf` 后续移除或更改 `flate2` 特性，需要同步重新选择 `zip` 的后端特性。

### P2.2 `sha2` 归一

- `Cargo.toml`：workspace `sha2` 从 `=0.10.9` 升到 `=0.11.3`；0.11.3 已由 `lopdf` 与 `tauri-codegen` 引入，无生产源码修改。
- 根/桌面 Windows normal 各移除 6 个旧 RustCrypto 栈包：
  `sha2@0.10.9`、`digest@0.10.7`、`crypto-common@0.1.7`、`block-buffer@0.10.4`、`cpufeatures@0.2.17`、`generic-array@0.14.7`。
- 根 SBOM 另移除 `version_check@0.9.5`；桌面 `block-buffer` 从 `0.12.2` 对齐到 `0.12.3`，消除跨锁版本差异。
- 预算根第三方 95→89、重复名 6→1（仅 `getrandom` 0.2/0.4）；桌面第三方 258→252、重复名 16→11（12 个额外版本）；移除 10 条已消失的旧栈白名单。
- 回归：6 个受影响 crate 的 lib 测试合计 51 passed（9/0/6/7/1/28），`document_content` 21 passed（0.49s），`local_import` 13 passed（0.74s）。
- 限制：完整 `cargo test --workspace` 本地运行因测试目标单并发编译耗时约 30 分钟仍未完成（同时有无关的 `bod-app` cargo 构建争用），已改为覆盖受影响 crate 的 lib 与 Provider 集成测试；CI `quality` 作业仍会执行全量 workspace 测试。

### P2.3 Tauri 默认特性裁剪

- `apps/desktop/src-tauri/Cargo.toml`：`tauri` 改为 `default-features = false`，显式保留：
  `wry`、`common-controls-v6`、`dynamic-acl`、`x11`、`dbus`；只移除 `compression`，保留 Linux 目标所需特性。
- 桌面 Windows normal 移除 `brotli@9.1.6`、`brotli-decompressor@6.4.2`、`alloc-no-stdlib@3.0.0`、`alloc-stdlib@3.0.0`（4 个包）；`lopdf` 自己的 `brotli-decompressor@5.0.3`、`alloc-no-stdlib@2.0.4`、`alloc-stdlib@0.2.4` 保留。
- 预算桌面第三方 252→248、重复名 11→8（9 个额外版本）；白名单移除 3 条；本步不改变根依赖。
- 验证：桌面 `cargo check --locked` 通过（40.78s）；裁剪后的 release 桌面构建通过（2m44s）。未进行真实桌面窗口/R4 UI smoke（12.5 当前受阻），因此 P2.3 只完成构建级验证。
- 二进制大小权衡见上表。

## 剩余重复与后续

当前允许的重复版本（均由 `dependency-budget.json` 记录原因与复核条件）：

- 根：`getrandom` 0.2.17 / 0.4.4（`ring 0.17` 与 `uuid`/`lopdf`）；
- 桌面：`getrandom` 0.2.17 / 0.3.4 / 0.4.4（`ring`、`tauri`、`uuid`/`lopdf`）；
- 桌面：`miniz_oxide` 0.8.9 / 0.9.1（`png`/Tauri codegen 与 `flate2`）；
- 桌面：`schemars`、`schemars_derive`、`serde_derive_internals`、`syn`（Tauri codegen 与 contracts 的构建期/过程宏版本分裂）；
- 桌面：`windows-sys` 0.61.2 / 0.101.0、`windows-link` 0.2.1 / 0.101.0（我们/muda/vibrancy 与 `dirs-sys` 的两代 Windows 绑定）。

这些重复名称主要来自上游对 major 版本的硬约束或构建期/过程宏分裂；继续强行归一需要改动上游版本组合或替换重依赖，收益低、风险高。

下一步仍为：

1. P3：对 `lopdf`、`skia-safe`、桌面壳替换分别做 ADR/所有者批准后再决定；本次未做。
2. P4：由所有者/法务决定发布物是否需要完整第三方声明及声明范围；当前 `THIRD_PARTY_NOTICES.md` 仍只列 5 个 MPL-2.0 组件，448 个非 MPL 组件缺完整声明。
3. 全量 workspace 测试由 CI `quality` 作业执行；本次本地补跑定向测试并记录限制。
4. 真实桌面/CUA 验收仍受 12.5 阻塞；后续需补桌面 smoke。

## 验证清单（本次执行）

- `node scripts/security/component-inventory.mjs --check`：453 个第三方组件、448 个缺完整声明、5 个已列 MPL-2.0；
- `node tests/security/check-dependency-budget.mjs --self-test` 与检查：通过（根 89、桌面 248）；
- 根/桌面 `check-supply-chain`：根 161 / 桌面 458 packages，许可允许且 SBOM current；
- 根 `cargo check --locked --release --workspace --all-targets`：通过；
- 桌面 `cargo check --locked` 与 `cargo build --locked --release`：通过；
- 受影响 6 包 lib 测试 51 passed；`document_content` 21 passed；`local_import` 13 passed；
- `npx -y @fission-ai/openspec@2.4.1 validate --all --strict`：8 passed；
- 架构依赖/约束检查、`check-security.mjs`：通过。
