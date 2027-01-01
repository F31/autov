# 依赖归一化与减依赖执行记录（P0–P3 评估、P4 最终声明）

- 日期：2027-01-01
- 范围：可复现组件清单（P0）、依赖预算门禁（P1）、`zip` deflate 归一（P2.1）、`sha2` 0.11 归一（P2.2）、Tauri 默认特性裁剪（P2.3）。
- P3 仅完成基于既有 Accepted ADR 的保持评估与触发条件记录（见文末），未执行任何替换；
- P4 在法务/所有者确认（2027-01-01，本项目作为开放、开源项目推进）后，完成
  Windows normal 候选集与最终 `THIRD_PARTY_NOTICES.md`；248 个候选全部覆盖，
  完整 SBOM 中 205 个组件不在当前 Windows 通知范围。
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

P4 最终通知后（2027-01-01）：Windows normal 248 个候选已全部列入
`THIRD_PARTY_NOTICES.md`；完整 SBOM 453 个第三方组件中 205 个不在该 Windows 通知范围
（其他平台、构建/测试或未启用特性等），由安全 SBOM 继续跟踪。上表“缺完整第三方声明”
列为 P4 前的历史序列。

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
- 全量回归（2027-01-01 续）：在 G02 锁定 FFmpeg 8.1.3 LGPL 构建下执行
  `cargo test --locked --release --workspace --no-fail-fast -- --test-threads=1`：
  107 个测试二进制，**676 passed / 0 failed / 2 ignored**（忽略项需要外部授权 URL/网络）。
  使用本机 FFmpeg master GPL 构建时曾出现 2 个 AAC `encoder_padding_samples`
  断言失败（期望 0，实测 640/144），在锁定 FFmpeg 下均通过，属工具链版本差异；
  另一次全量运行有 worker 取消测试等待 `root.pid` 超时，单独重跑 1.33s 通过，
  最终全量复跑通过。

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

1. P3：评估已完成并记录触发条件（见文末 P3 评估）；当前保持 `lopdf`、Skia 与 Tauri，未执行替换。
2. P4：所有者/法务已确认（2027-01-01）本项目作为开放、开源项目推进；最终 `deployment/THIRD_PARTY_NOTICES.md` 已生成并覆盖 248 个 Windows 分发候选（0 例外，含 6 个上游补充许可文本）；完整 SBOM 中 205 个组件不在当前 Windows 通知范围，若发布其他平台需扩展候选集与通知。
3. 全量 workspace 测试已在本机以锁定 FFmpeg 8.1.3 LGPL 构建通过（107 个测试二进制，
   676 passed / 0 failed / 2 ignored）；CI `quality` 作业仍会执行全量测试，建议 CI/
   发布环境固定 FFmpeg 版本，避免 master 构建的编码器 padding 报告漂移。
4. 真实桌面/CUA 验收仍受 12.5 阻塞；后续需补桌面 smoke。

## 验证清单（本次执行）

- `node scripts/security/component-inventory.mjs --check`：453 个第三方组件、248 个列入 `THIRD_PARTY_NOTICES.md`、205 个不在当前 Windows 通知范围、5 个 MPL-2.0；
- `node scripts/security/windows-distribution-candidates.mjs --check`：248 个候选组件（根 89、桌面 248 的并集），248 项已列声明、0 项缺声明；
- `node scripts/security/third-party-notices.mjs --verify-sources` 与 `--check`：248 个候选、241 个包内许可文件、6 个上游补充、1 个 MPL 替代、0 例外、181 个去重文本块；通过；
- `node tests/security/check-dependency-budget.mjs --self-test` 与检查：通过（根 89、桌面 248）；
- 根/桌面 `check-supply-chain`：根 161 / 桌面 458 packages，许可允许且 SBOM current；
- 根 `cargo check --locked --release --workspace --all-targets`：通过；
- 桌面 `cargo check --locked` 与 `cargo build --locked --release`：通过；
- 受影响 6 包 lib 测试 51 passed；`document_content` 21 passed；`local_import` 13 passed；
- 全量 workspace 测试（锁定 FFmpeg 8.1.3 LGPL，`--no-fail-fast`，`--test-threads=1`）：
  107 个测试二进制，676 passed / 0 failed / 2 ignored；
- `npx -y @fission-ai/openspec@2.4.1 validate --all --strict`：8 passed；
- 架构依赖/约束检查、`check-security.mjs`：通过。
- `cargo audit 0.23.0 --file Cargo.lock --deny warnings` 与桌面锁同命令：
  exit 0（加载 1722 条 RustSec 公告）。
- `.github/workflows/security.yml` 已增加桌面锁审计步骤
  `cargo audit --file apps/desktop/src-tauri/Cargo.lock --deny warnings`。

## P3 重依赖评估（续，2027-01-01）

本轮未修改生产依赖或架构，仅依据既有 Accepted ADR 与当前实测规模评估，
避免与已冻结决策冲突。实测命令均为 Windows normal 子树、按包去重：

| 依赖 | 当前规模 | 既有决策 | 评估结论 |
|---|---:|---|---|
| `lopdf` | 54 个包（`cargo tree -p lopdf`） | `reports/ADR-2026-12-25-v096-document-content-extraction-dependencies.md` 已接受用 `lopdf 0.48.0` 做有界 PDF 文本提取，禁止用于页面渲染 | 保留，不启动替换 |
| `skia-safe` | 3 个 crate + 原生 Skia 库 | G01 报告与 V09-ADR07 冻结 rust-skia 为 S0 默认 Renderer | 保持现状；更换需新 ADR 并满足 S1 门槛 |
| Tauri 桌面壳 | Windows normal 子树 199 个包（`wry` 39、`tao` 63） | 当前为薄桌面壳；尚无依赖数/体积硬预算 | 保持 Tauri；仅在所有者设定明确硬预算后做 Windows-first wry PoC |

**稳定升级路径复核（2027-01-01）**：`cargo info tauri@2` 返回 2.13.1（当前锁定），
`tauri-build@2` 2.8.1、`tauri-utils@2` 2.11.1、`tauri-codegen@2` 2.8.1 均为当前稳定线；
`tauri 3.0.0-alpha.7` 仍是 alpha，不作为生产升级；`png@0.18` 最新为 0.18.1（当前）。
因此无法通过稳定版本升级消除剩余 `schemars`/`syn`/`windows-*`/`miniz_oxide` 等重复，
保持现状并登记。

`lopdf` 已设置 `default-features = false`；其剩余特性（`async`、`chrono`、
`embed_image`、`font_embedding`、`jiff`、`serde`、`time`、`wasm_js` 等）
均未启用。剩余直接依赖（`aes`、`cbc`、`ecb`、`md-5`、`sha2`、
`brotli-decompressor`、`flate2`、`encoding_rs`、`nom`、`indexmap`、
`weezl`、`stringprep`、`getrandom`、`rangemap` 等）分别服务于 PDF 加密解析、
压缩/编码与对象图解析；继续裁剪会去掉 PDF 文本导入本身，不能作为纯特性清理。

将 PDF 导入改为可选能力或替换为其他解析器，会改变 Base 文档内容范围或需要
重新验证加密 PDF 拒绝、外部实体不解析、页数/资源限制与真实文档样本，
必须按新 ADR/所有者批准执行；当前没有满足这些条件且明显更轻的替代方案证据。
因此本轮的 P3 结论是**暂不更换，登记触发条件**：

1. `lopdf`：出现经安全与功能验证的更小实现，或产品批准把 PDF 文本导入移出默认
   Base 能力，或设定无法满足的依赖/体积硬预算。
2. `skia-safe`：G01/S1 门槛失败或产品决定更换 Renderer；按 V09-ADR07 走新 ADR，
   不在依赖治理中静默切换。
3. Tauri 壳：所有者给出明确的 Windows 依赖数/安装包体积硬预算后，先做复用现有
   工作台与两个命令/媒体协议的 Windows-first wry/tao PoC，再决定是否写替换 ADR。

因此 P3 未产生新的依赖削减，但形成了可追溯的保持决策；继续减依赖的下一步必须
以这些触发条件或产品范围变更为前提，而不是继续强行合并剩余 major 版本。

## P4 分发候选集与最终许可声明

- 新增 `scripts/security/windows-distribution-candidates.mjs`，复用
  `scripts/security/dependency-tree.mjs` 的 Windows normal 解析与
  `reports/S1-2027-01-01-v096-security-12.4-third-party-license-inventory.json`，
  生成 `reports/S1-2027-01-01-v096-windows-normal-distribution-candidates.json` 与
  `reports/S1-2027-01-01-v096-windows-normal-distribution-candidates.md`；
- 当前候选口径：根 Windows normal 第三方 89 个、桌面 248 个，合并 **248** 个候选组件；
  完整 SBOM 第三方组件 453 个，其中 205 个不在 Windows normal 候选集；
- 候选集包含 proc-macro/codegen 链上的 normal 依赖，排除 dev/test、其他平台目标与
  未启用可选特性；它是当前 Windows 通知的保守范围；
- CI 安全作业新增 `node scripts/security/windows-distribution-candidates.mjs --check`；
- 所有者/法务确认（2027-01-01）：本项目作为开放、开源项目推进；随后生成最终
  `deployment/THIRD_PARTY_NOTICES.md`（635,170 字节）；
- 最终通知覆盖 248 个 Windows normal 候选：
  - 241 个在包内找到许可/版权文件；
  - 6 个候选的包内许可文本由上游仓库补充，来源记录在
    `docs/security/notice-source-additions.json`，文件位于
    `deployment/licenses/upstream/`：
    `alloc-stdlib@0.2.4`、`skia-bindings@0.159.0`、`skia-safe@0.159.0`、
    `webview2-com@0.39.1`、`webview2-com-macros@0.8.1`、`webview2-com-sys@0.39.1`；
  - 1 个 MPL-2.0 候选（`selectors`）使用现有
    `deployment/licenses/MPL-2.0.txt`；
  - 0 个例外；461 个许可文件条目、181 个去重文本块、585,355 字节许可文本；
- 覆盖索引：`reports/S1-2027-01-01-v096-third-party-notice-coverage.json`
  （217,919 字节）；
- 完整 SBOM 中 205 个不属于 Windows normal 候选的组件不在本 Windows 通知中；
  若新增其他平台发布，需按同一生成器扩展候选范围与通知；
- CI 安全作业执行 `node scripts/security/third-party-notices.mjs --check`；
  本地以 `--verify-sources` 从锁定 crate 源码重新生成并比对最终通知与覆盖索引；
- 最终通知已按法务确认生成，不再使用草案状态；本项目未修改任何上游代码。
