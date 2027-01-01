# 桌面 Tauri 依赖 MPL-2.0 许可评审包（已批准）

> 状态：**已批准（2026-12-19）**。项目所有者明确要求将 `MPL-2.0` 加入全局 `allowed_licenses`；`docs/security/supply-chain-policy.json` 已更新，根工作区与桌面供应链检查均已通过。发布时仍需保留 MPL 许可文本、NOTICE/版权声明与上游源码获取说明。
> 日期：2026-12-19
> 关联：任务 8.1/15.3、`apps/desktop/src-tauri/Cargo.lock`、`reports/sbom-desktop.cdx.json`。
> 2027-01-02 更新：所有者/法务确认开源推进后，最终 `deployment/THIRD_PARTY_NOTICES.md` 已覆盖 Windows normal 候选 248/248、缺失 0；下文“仍未关闭/仅覆盖 MPL”为历史状态，已由 2027-01-01 依赖治理更新取代。

## 阻塞事实

`cargo metadata` 对桌面独立 lock 解析出 440 个包，crates.io 来源；`cargo audit --file apps/desktop/src-tauri/Cargo.lock` 为 **0 漏洞**。`tests/security/check-supply-chain.mjs --manifest-path apps/desktop/src-tauri/Cargo.toml --sbom reports/sbom-desktop.cdx.json` 按根策略检查时发现 5 个 MPL-2.0 包未在 `docs/security/supply-chain-policy.json` 的允许清单中。

| 包 | 版本 | 上游仓库 | 在 Tauri 依赖图中的位置 | 分发属性判断 |
|---|---|---|---|---|
| `cssparser` | 0.38.0 | https://github.com/servo/rust-cssparser | `tauri-build → tauri-utils/build-2 → dom_query → cssparser` | 构建期工具链（tauri-build/tauri-codegen/tauri-macros） |
| `cssparser-macros` | 0.7.1 | https://github.com/servo/rust-cssparser | `cssparser` 的过程宏依赖 | 构建期 |
| `dtoa-short` | 0.3.5 | https://github.com/upsuper/dtoa-short | `cssparser` 数字序列化 | 构建期 |
| `selectors` | 0.41.0 | https://github.com/servo/stylo | `dom_query → selectors` | 构建期 |
| `option-ext` | 0.2.0 | https://github.com/soc/option-ext.git | `tauri → dirs → dirs-sys → option-ext` | 运行期（Tauri 的 dirs 依赖） |

说明：

- `tauri-build` 显式启用 `tauri-utils` 的 `build-2` feature，该 feature 启用 `html-manipulation-2`，从而引入 `dom_query → cssparser/selectors`。
- `tauri` 运行期只启用 `tauri-utils` 的 `resources`；CSS 解析链没有作为 Tauri 运行期 normal dependency 直接出现在应用依赖调用中。
- `dirs` 是 `tauri` 的非可选运行期依赖（`version = "7"`），所以 `option-ext` 是当前最明确的运行期 MPL 依赖。
- 以上“构建期/运行期”是对依赖图的工程判断，不是法律结论；构建工具、容器镜像、源码包与 SBOM 的分发范围仍需评审者确认。

### 版本规避探测结果

用独立临时 manifest 分别解析 `tauri = "=2.0.0"`、`"=2.4.1"`、`"=2.8.0"`（并同时声明对应 `tauri-build`），检查解析后的依赖图：

| Tauri 声明版本 | 解析结果中的 MPL 包（含传递依赖） |
|---|---|
| 2.0.0 | `cssparser 0.38.0/0.29.6`、`cssparser-macros 0.7.1/0.6.1`、`dtoa-short 0.3.5`、`option-ext 0.2.0`、`selectors 0.41.0/0.24.0` |
| 2.4.1 | `cssparser 0.38.0/0.29.6`、`cssparser-macros 0.7.1/0.6.1`、`dtoa-short 0.3.5`、`option-ext 0.2.0`、`selectors 0.41.0/0.24.0` |
| 2.8.0 | `cssparser 0.38.0/0.29.6`、`cssparser-macros 0.7.1/0.6.1`、`dtoa-short 0.3.5`、`option-ext 0.2.0`、`selectors 0.41.0/0.24.0` |

结论：在已探测的 Tauri 2.x 版本上降级仍会解析出 MPL 依赖；该探测只说明依赖图，不代表对旧版安全修复或兼容性的推荐。当前不把降级作为解除阻塞的方案。

## Tauri 特性/版本侧的可移除性核查

- `dom_query` 由 `tauri-build` 的 `tauri-utils/build-2` 与 `tauri-codegen` 的构建链启用；`tauri` 的普通运行时 feature 没有暴露关闭 `tauri-build` 的 `tauri-utils/build-2` 的开关。
- `dirs` 是 `tauri` 的非可选依赖；关闭 `wry` 等默认 feature 不能移除它。
- 因此仅通过 `Cargo.toml` feature 开关无法移除全部 MPL 包。降级 Tauri 会改变安全更新与兼容性，且未证明旧版本依赖集合满足策略；切换 `wry`/`tao` 或其他 GUI 框架会改变已批准的 Tauri 2 架构基线，需要独立 ADR 和重新验收。

## 建议决策（需项目所有者/法务批准）

优先评估**逐包精确例外**，不是全局允许 MPL：

1. 确认允许 Tauri 桌面壳分发：为以上 5 个 `name@version`（或经确认仅运行期需要的精确子集）记录 `license_exceptions`，包含 `reason`、`owner`、`reviewed_at`。
2. 确认分发物包含 MPL 许可文本、NOTICE/版权声明与上游源码获取 URL；如修改这些文件，记录修改与源码提供方式。
3. 批准后重新运行 `cargo audit --file apps/desktop/src-tauri/Cargo.lock`、桌面 supply-chain 检查、SBOM 生成与 release 打包复验，才把 `autov-desktop.exe` 纳入发布 zip。
4. 若不批准，则桌面壳继续作为本地构建/测试进展，不进入正式发布；Core/CLI 六个二进制的发布包不受影响。

## 当前状态

- 已于 2026-12-19 将 `MPL-2.0` 加入全局 `allowed_licenses`。
- 根供应链检查：129 packages、许可允许、SBOM current。
- 桌面供应链检查：440 packages、许可允许、SBOM current；`cargo audit --file apps/desktop/src-tauri/Cargo.lock` 为 0 漏洞。
- 仍需在桌面发布物中附 MPL 许可文本、NOTICE/版权声明与上游源码获取说明；`autov-desktop.exe` 尚未加入 `dist/` 发布包或 release workflow 发布物，因为桌面打包/安装器步骤尚未完成。
- 审批负责人、日期与结论：**项目所有者；2026-12-19；按要求加入全局 allowed_licenses**。

---

## 2026-12-31 复核更新

- 当前 SBOM：根工作区 **169** 个组件、桌面 **469** 个组件
  （`reports/sbom.cdx.json` / `reports/sbom-desktop.cdx.json`），
  组件名称/版本集合分别与 `Cargo.lock` / `apps/desktop/src-tauri/Cargo.lock` 一致；
- 自 2026-12-19 以来的依赖图变更：
  - `zip 2.2.2 → 9.0.5`（修复 7 条 RUSTSEC 漏洞）；
  - `lopdf` 关闭默认特性（移除 `chrono`、`rayon` 及其传递依赖）；
  - `field-offset 0.3.7 → 0.3.8`；
- MPL-2.0 组件集合未变，仍为 5 个：`cssparser 0.38.0`、
  `cssparser-macros 0.7.1`、`dtoa-short 0.3.5`、`option-ext 0.2.0`、
  `selectors 0.41.0`。五者均列于 `deployment/THIRD_PARTY_NOTICES.md`，
  `licenses/MPL-2.0.txt` 随验证包提供（16,726 字节）；
- 上文 “440 packages” 与 “`autov-desktop.exe` 尚未加入 dist” 为
  2026-12-19 历史状态；当前验证包已包含 `autov-desktop.exe`，
  并随包提供桌面 SBOM 与 `desktop-cargo.lock`；
- 复核时供应链检查：根 169 / 桌面 469 packages，许可允许且 SBOM current；
  `cargo audit 0.23.0` 对两把锁加 `--deny warnings` 均通过
  （RustSec advisory-db commit `6aaad571`，2026-12-31，0 vulnerabilities/0 warnings）；
- **仍未关闭**：`THIRD_PARTY_NOTICES.md` 目前只覆盖 MPL-2.0 组件，
  未随包提供 MIT、Apache-2.0、BSD-3-Clause、ISC、Unicode-3.0、Zlib、
  Unlicense、0BSD、CC0-1.0、MIT-0 等许可所要求的第三方版权/许可文本
  （SBOM 仅记录许可表达式与包元数据）。需所有者/法务完成逐项评审，
  并决定发布物附带的完整第三方声明后，才可关闭 12.4 的许可评审项。

## 2027-01-01 依赖治理更新

- 当前 SBOM：根 **161** 个组件、桌面 **458** 个组件；上文 2026-12-31 的
  169/469 为历史快照；
- 当前第三方组件清单 **453** 项（根 155、桌面 451、仅根 2），
  MPL-2.0 仍为 5 项（根 SBOM 不含这些 MPL-2.0 组件），
  最终通知覆盖 Windows normal 候选 248 项（含这 5 个 MPL-2.0）；
  完整 SBOM 中 205 项不在当前 Windows 通知范围；
- 桌面壳已关闭 Tauri `compression` 特性，移除 Tauri 侧 brotli 链；
  `option-ext` 仍在运行期 `dirs` 链上，其余 4 个 MPL-2.0 组件仍在
  构建/codegen 链上，5 项声明范围未变化；
- Windows normal 第三方预算：根 89、桌面 248；重复版本白名单见
  `docs/security/dependency-budget.json`；
- 组件清单生成器：`scripts/security/component-inventory.mjs`；本轮依赖治理
  已在法务确认（2027-01-01：本项目作为开放、开源项目推进）后生成最终
  `deployment/THIRD_PARTY_NOTICES.md`；
