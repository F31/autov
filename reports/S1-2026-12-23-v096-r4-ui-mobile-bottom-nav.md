# V0.9.6 R4 移动端底部导航（2026-12-23）

源提交：`28a3014`（capture 时 sourceDirty=true：working tree 含随后提交的 mobile bottom-nav CSS；运行时其余同 28a3014）
构建：desktop 5m11s；zip 26,147,693 字节；SHA-256 `bd8871d11186099c2d4db26a2fb23e6b41c10f0ade4a631688a927488334f367`

## 变更

仅在 `@media (max-width: 900px)` 的最终移动覆盖内：

- `.rail`：从横向滚动条改为 `position: fixed; left:0; right:0; bottom:0; z-index:5`
  - `display:grid; grid-template-columns:repeat(7,minmax(0,1fr))`（首页/项目/工作台/素材/任务/交付/设置）
  - active 改用顶部 3px 指示（`box-shadow: inset 0 3px 0 var(--blue)`）
  - 高度约 57px，含 `env(safe-area-inset-bottom)`
- `#app.shell`：`padding-bottom: calc(62px + env(safe-area-inset-bottom))`，让页面滚动内容不被固定导航遮挡
- `.feedback-toast`：底部 `calc(72px + env(...))`，避开导航与 toast 重叠
- 桌面 `≥901px` rail 完全不变

## 实测（CDP，M2 390×844）

- rail：`position=fixed`，`display=grid`，7 列，7 个 rail-item，宽 382，高 57
- `top=787`、`bottom=844`（与 innerHeight 对齐）
- active=`工作台`
- shell padding-bottom=`62px`
- scrollWidth 382 / innerWidth 390，无横向溢出

## 移动基线 / 审计

重拍 `reports/ui-baselines/2026-12-23-r4-workbench-mobile/` 的 M1–M3：

| 档位 | 新 rail | 旧 rail | 新 scrollHeight | 旧 scrollHeight | 截图变化 |
|---|---:|---:|---:|---:|---|
| M1 768×1024 | 760×57 | 760×58 | 1728 | 1724 | 是 |
| M2 390×844 | 382×57 | 382×66 | 1767 | 1771 | 是 |
| M3 360×800 | 352×57 | 352×66 | 1787 | 1791 | 是 |

M1–M3 × 10 主状态 axe 复验：

- M1：violations=0，incomplete=10
- M2：violations=0，incomplete=10，nodes=157
- M3：violations=0，incomplete=10

没引入新的 violations 或 incomplete（每个状态仍有 1 个 gradient color-contrast 等 incompletes）。

## 产物

- 移动基线：`reports/ui-baselines/2026-12-23-r4-workbench-mobile/manifest.json`（sourceCommit=28a3014, dirty）
- 审计：`reports/ui-audits/2026-12-23-r4-axe/after-mobile-bottomnav-axe.json`（M1–M3 30 captures）
- 复现：

```powershell
node scripts/capture-ui-baseline.mjs --port 9333 --preset mobile --states current `
  --out reports/ui-baselines/2026-12-23-r4-workbench-mobile
node scripts/capture-ui-baseline.mjs --port 9333 --preset mobile --states all --axe target/axe.min.js `
  --out target/ui-audit-mobile-bottomnav
```

## 范围

这是移动端底部导航的第一步；移动抽屉/手势/更多窄窗交互仍待继续。桌面与 D1–D6 截图基线不受此 max-width:900 样式影响。
