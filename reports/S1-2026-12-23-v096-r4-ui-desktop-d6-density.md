# V0.9.6 R4 桌面短窗口优化（D6 960×640）

日期：2026-12-23（移动端回退 `09dafd5` 之后）
源提交：`09dafd5`（capture 时 sourceDirty=true，含随后提交的 D6 CSS）

## 问题

Tauri 最小窗口 960×640（D6）下 centerpane 高度 497 全被占满：

- previewtoolbar 46
- stage **174**
- transport 51
- timeline 185
- stage.note 41

导致 16:9 的 stage 只有 174 高，是已知最小窗口可用性短板。

## 优化

仅新增桌面短高度媒体查询：

```css
@media (min-width: 901px) and (max-height: 700px) {
  .mainpane > p { display: none; }
}
```

- 仅 ≥901px 且高度 ≤700 的桌面短窗生效
- D1–D5（宽度更大/高度更高）完全不受影响
- 不改变移动端（移动端范围已撤销）
- 移除 stage 下面那行非关键提示（当前显示已采用版本与稳定选区）；保留 toolbar/transport/timeline/status

## 实测

D6 960×640（当前 desktop 构建）：

| 状态 | 优化前 stage | 优化后 stage | overflow |
|---|---:|---:|---|
| workbench-timeline | 454×174 | **454×215**（+41） | false / false |
| workbench-animation | 454×359 | **454×400**（+41） | false / false |

- `workbench-brief` / `workbench-storyboard` 无 stage 区域，不适用
- D1–D5 的 state/geometry/screens 与优化前（回退后复测 `target/ui-rollback-desktop-check`）相同：D1–D5 5 档 25 张图逐个 hash 相同
- 全部 6 档 `overflow.x=false / overflow.y=false`

## 基线刷新

D6 优化后重拍桌面截图基线（sourceCommit=09dafd5, sourceDirty=true）：

| 集合 | 总数 | 与旧基线相同 | 变化 | 新增 |
|---|---:|---:|---:|---:|
| current D1–D6 | 6 | 1 | 5 | 0 |
| matrix 60 | 60 | 39 | 21 | 0 |
| variants 48 | 48 | 34 | 14 | 0 |
| overlays 18 | 18 | 4 | 14 | 0 |
| faults | 6 | 6 | 0 | 0 |
| fault-export | 6 | 2 | 4 | 0 |

说明：

- D6 的实质变化只有 matrix 的 animation/timeline 两个 state（stage 增高）；其它 hash 变化来自回退后重拍与原有小像素绘制漂移（state JSON 不同项仅 2 个 stage 高度）。
- 当前工作台的 D1–D5 baseline 相对回退前有 25–43px 小区域差异（D4 34px 等，此前已记录），不是布局变化。
- D6 截图大小从 115,127 → 116,091；current 6 张合计 959,308 bytes。

## 产物

- 优化后 current baseline：`reports/ui-baselines/2026-12-23-r4-workbench/`
- matrix / variants / overlays / faults / fault-export 均已按 D6 重拍
- 验证截图：`target/ui-d6-density-check`
- 复现：
  ```powershell
  node scripts/capture-ui-baseline.mjs --port 9333 --preset desktop --states current `
    --out reports/ui-baselines/2026-12-23-r4-workbench
  ```

## 验证 / 构建

- Node 237 passed；Rust 391 / 2 ignored；OpenSpec strict 8 passed
- desktop 4m55s；zip 26,147,358 字节；SHA-256 `786e68de0757a8aa60565448bcddffaf4f4a3a8644bf9818f3b9a0e810999d60`
- Host 19724 / desktop 48264
- 移动端范围为已撤销；未恢复任何 mobile CSS（scope correction `09dafd5`）
