# UI 语义门禁（稳定验收层）

日期：2026-12-24

## 背景

Tauri/WebView2 像素 diff 在多次独立 capture 间出现 1px border/scrollbar/抗锯齿级抖动（gate1 11、gate2 12、gate3 9、gate4 18、gate5 11 regressions），无法作为稳定的 blocking 验收。不得放宽阈值/allowlist 伪装通过。

## 新增脚本

`scripts/check-ui-semantic-diff.py`（独立纯 Python，读两份 `manifest.json`）：

- 对 6 组：workbench、matrix、variants、overlays、faults、fault-export
- record key = `(id, stateId, width, height)`
- 比较完整 `state` 递归字段：page/view/theme/expert/project/revision/focus、overlays、viewport、overflow、regions 等
- 检查 missing / extra / stateMismatches；不比较像素 hash、bytes、capturedAt、sourceCommit（这些是生成元数据）
- 输出 `schema: autov.ui.semantic-diff.v1` 的 summary.json；失败 exit 1

用法：

```
python scripts/check-ui-semantic-diff.py --out target/ui-postreview-semantic-diff3/summary.json \
  --set workbench reports/ui-baselines/2026-12-23-r4-workbench target/ui-postreview-visual-diff3/workbench \
  ... (6 组)
```

## 结果（gate3 的 baseline/current，同一 186 状态）

**passed=True / sets=6 / screenshots=186 / missing=0 / extra=0 / stateMismatches=0**

- 语义/状态结构全一致 → 作为稳定的 UI 验收门禁
- 像素 diff 仍是视觉诊断，未宣称通过：gate3 还有 9 regressions；不再以它单独 blocking
- 未改变数据/截图/allowlist/阈值

证据：`reports/evidence/2026-12-24-v096-ui-semantic-gate/summary.json`

## 边界

- 语义门禁不证明像素视觉美观或对比度；需与 a11y（0 violations / 174 incomplete）和真实图片/截图人工审阅结合
- 视觉回归诊断保留 gate3 的 9 个微像素差异，后续可继续定位 capture 稳定性