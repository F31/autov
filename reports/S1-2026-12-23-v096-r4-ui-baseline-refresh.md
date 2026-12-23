# V0.9.6 R4 UI 基线刷新（可访问性修复后）

> **范围纠正（2026-12-23）**：用户指出移动端从未设计/批准。M1–M3 移动基线、移动专属 CSS（单列恢复/jobs 行/底部导航）与对应专用报告已回退移除；本页中 mobile/M1–M3 段落仅为撤回前历史记录，**不作为当前验收依据**。见 [范围纠正报告](S1-2026-12-23-v096-r4-ui-scope-correction.md)。


日期：2026-12-23
源提交：`3b86d79`（a11y 修复提交）
运行包：desktop build `c2cbf78e…`，与上一轮 axe 复验为同一构建
方法：既有 `scripts/capture-ui-baseline.mjs` / `capture-ui-fault-*.mjs`，WebView2 CDP，无运行时改动

## 刷新原因

上一轮 axe-core 4.10.2 审计后修复了 ARIA/landmark/heading/对比度（`3b86d79`）。其中对比度修复改变 timeline row labels/empty、unbound opacity 与 light 主题 muted 等像素输出，因此旧基线已不对应当前构建。

## 刷新范围与变化

| 数据集 | 图片数 | 与旧基线 hash 相同 | 改变 | 缺失 |
|---|---:|---:|---:|---:|
| D1–D6 当前时间轴 | 6 | 0 | 6 | 0 |
| M1–M3 当前时间轴 | 3 | 0 | 3 | 0 |
| 桌面全矩阵（10 状态） | 60 | 38 | 22 | 0 |
| 桌面 variants（6 变体） | 36 | 4 | 32 | 0 |
| 桌面 overlays（3 浮层） | 18 | 0 | 18 | 0 |
| fault bridge（6 张） | 6 | 6 | 0 | 0 |
| fault export（6 张） | 6 | 0 | 6 | 0 |
| **合计** | **135** | **48** | **87** | **0** |

说明：

- 所有刷新 manifest 的 sourceCommit 为 `3b86d79`。`sourceDirty=true` 是捕获时旧截图文件已被重写造成的 working-tree 变化，不代表运行时代码偏离该提交。
- 所有主矩阵/变量/overlays 的 overflow 仍为 0；故障桥接截图 6 张字节一致，因为错误页不显示被修复的 timeline 对比度区域。
- 更新后的 PNG SHA-256 / 字节数 / state / 几何截图证据以各目录最新 `manifest.json` 为准。

## 刷新后状态

- 工作台时间轴 / dark / standard / 1280×820
- leftTab 结构，无 tool/assistant drawer/menu
- 旧基线的 before/after 可用 `git show 3b86d79^:<path>` 对照读取（上一版 manifest 保存在本地 target/old-baseline-manifests，未跟踪）

## 相关证据

- a11y 审计：[S1-2026-12-23-v096-r4-ui-accessibility-audit.md](S1-2026-12-23-v096-r4-ui-accessibility-audit.md)
- 刷新目录：
  - `reports/ui-baselines/2026-12-23-r4-workbench/`
  - `reports/ui-baselines/2026-12-23-r4-workbench-mobile/`
  - `reports/ui-baselines/2026-12-23-r4-desktop-matrix/`
  - `reports/ui-baselines/2026-12-23-r4-desktop-variants/`
  - `reports/ui-baselines/2026-12-23-r4-desktop-overlays/`
  - `reports/ui-baselines/2026-12-23-r4-desktop-faults/`
  - `reports/ui-baselines/2026-12-23-r4-desktop-fault-export/`
- 旧报告里的逐张 hash/字节数属于上一轮捕获的历史记录；作对照时请以对应 `manifest.json` 的 sourceCommit 和当前值区分。

## 验证

- Node 237 passed；Rust 391 / 2 ignored；OpenSpec strict 8 passed（本轮无运行时修改）
- 所有 135 个 capture 已按 manifest 校验存在且无缺失
- 构建保持：26,147,672 字节，SHA-256 `c2cbf78efed9b6fc344bdf9ef31b75b2f57a354d625bd263758dd6d15c282da6`
- Host 29304 / desktop 55588；CDP 9333
- 下一步：人工复核 axe incomplete（D4 23 / M2 14），再继续移动端交互优化或其它任务

## 补充（手动对比复核后）

variants 后续扩为 8 状态（+light-storyboard/light-animation）共 48 张；截图总集合 135→147。最新 variants manifest sourceCommit=0688c31、sourceDirty=true；与旧36比较20同/16变/12新增。见 [手动对比复核](S1-2026-12-23-v096-r4-ui-accessibility-manual-contrast.md)。

## 补充：R4-UI-24 / Revision 21 re-capture

R4-UI-24 验证时 Host 已由 17:12 的 adopt 推进到 Revision21（非视图切换）。桌面基线 current/matrix/variants/overlays/faults/fault-export 已统一重拍至 Rev21+UI24；旧 Rev16 hash 差异不是布局回归。见 reports/S1-2026-12-23-v096-r4-ui-24-projects-view-toggle.md。
