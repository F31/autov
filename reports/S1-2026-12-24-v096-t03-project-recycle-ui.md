# V096-T03 切片：项目回收站 UI 路径（2026-12-24）

## 结论

补齐此前缺失的真实 GUI **移入回收站**入口，并验证：

`进行中 → 已归档 → 回收站（筛选可见）→ 还原 → 进行中`

归档只读也在真机验证：继续编辑并尝试草稿保存被 Host 拒绝、输入保留。**V096-T03 仍为部分证据，未整体通过**：旧库迁移与备份恢复的完整端到端仍未重验；不把本切片当 T03 整体通过。

## 代码

- `pages/projects-page.mjs`
  - active / archived 项目卡新增 `projects.recycle` 按钮 → `onStateChange(project, "recycled")`
  - recycled 项目不显示回收站按钮，只保留 `projects.restore` → active
  - `projects.action.recycled` 提示
- `project-operations-controller.mjs`
  - `changeState` 正确区分 `archived` / `recycled` / `restored` actionState（此前 recycled 会误显示 restored）
- i18n 中英文 `projects.recycle`、`projects.action.recycled`
- tests：项目页三态按钮集合/点击目标、controller recycled actionState

Node：**249 passed / 0 failed**

## 真机路径（T:\ws，隔离 workspace，宿主 current build）

先用 CLI 在隔离 T:\ws 新建 `r4-t03-recycle-ui`（T03 回收站验证）。真机 Projects 页搜索并操作：

1. 初始 active：按钮含 **归档 / 移入回收站**
2. 点击“归档”：
   - 卡片状态 **已归档**
   - 提示 **项目已归档**
   - 按钮变 **还原 / 移入回收站**
3. 点击“移入回收站”：
   - 卡片状态 **回收站**
   - 提示 **项目已移入回收站**
   - 按钮只剩 **还原**（不再能重复移入）
4. 点筛选“回收站”：该卡仍可见
5. 点击“还原”：卡片消失于回收站筛选，提示 **项目已还原**
6. 切回全部：卡片状态 **进行中**，按钮恢复归档/移入回收站

### 归档只读真机检查

归档后点“继续编辑”进入该项目，草稿 tab 输入：

```
T03 归档只读尝试
```

自动保存被 Host 拒绝：UI 显示“保存失败；输入内容仍保留在本机 / 项目正被其他操作占用；你的输入仍保留可复制，请稍后重试。”，输入仍在；项目仍为已归档。随后点“还原”回 active，未留下归档状态。

（UI 把 Host 的 read_only/busy 统一显示为 project busy；这证明保存被拒绝并保留输入，但错误分类仍可后续细化。）

## Gate / axe / 构建

- 新增回收站按钮后先跑视觉 gate：
  - 首次受重启后 expert=true/selection none 影响，重拍当前状态基线
  - 1px 边缘噪声（D1 projects 底部行 / D6 checks-open 1 列）重拍 matrix 后消失
  - 最终 gate：144 screenshots = **110 same + 34 minor noise + 0 regression/missing/extra/stateMismatch**，passed
- axe：
  - all60：**0 violations / 60 rules / 504 nodes**
  - variants48：**0 violations / 48 rules / 411 nodes**
- desktop rebuild **4m56s**
- zip **26,162,690 bytes**
- SHA-256 `985bed7cf6c158c0ce38261e8e54adb0646187e86b4c1e24630333dca0d2006b`
- 当前 demo 恢复 Host **40928** / desktop **56548**；T:\ws 测试卷仍在（可管理员卸载）
- 只修改隔离 T:\ws 的测试项目；demo 数据未改
- 所有 6 组视觉基线已按当前 standard/dark/selection 状态重拍并提交

## 仍未完成（T03）

- 旧库迁移端到端
- 备份恢复完整端到端（备份 JSON → 恢复独立副本 → 原项目/草稿/命名版本/交付不变）
- 活动任务 / 未知远端状态阻止误删的真实桌面路径（Host 合同测试已有，需补真实 GUI）
- 归档只读错误的 UI 细分类（read_only vs busy）可继续改进，不影响拒绝与输入保留

## 产物

- `reports/ui-audits/2026-12-23-r4-axe/after-t03-all-axe.json`
- `reports/ui-audits/2026-12-23-r4-axe/after-t03-variants-axe.json`
- `reports/ui-audits/2026-12-23-r4-visual-diff/after-t03-summary.json`
- `target/ui-t03-recycle-diff/diff/summary.json`

## 2026-12-24 后续：归档只读错误文案分类修复

T03 真机暴露：`drafts-controller.classifySaveError` 将 `project_read_only` 与 `project_busy` 都映射到 `drafts.errorBusy`，归档项目保存被误显示“项目正被其他操作占用…”（实际是归档只读）。

- 修复：`project_read_only` → `drafts.errorReadOnly`；`project_busy` 仍 `drafts.errorBusy`
- 新增中英文 `drafts.errorReadOnly`：“项目当前只读（已归档或处于回收站）；你的输入仍保留可复制，请还原或切换到可写项目后再保存。”
- 新增 drafts-controller 单测覆盖 readOnly 与 busy 分支
- Node 249 passed

真机复验（隔离 T:\ws，`r4-t03-recycle-ui`）：归档后继续编辑并输入 `T03 只读提示验证` → 界面显示新只读文案、无 busy 误报、输入保留、显示本机未保存恢复副本；之后还原项目为进行中。归档只读仍是 Host 强制，UI 仅纠正错误解释。

- 重建 4m53s；zip 26,162,937 bytes；SHA-256 `1a426d6543a9d7f3e11c4ae2293c7247193d85c733fae1a0b2842550dc06f71e`
- 证据 `reports/evidence/2026-12-24-v096-t03/readonly-error-text.json`
- 本轮仅错误文案分类变更（未改正常态布局）；上次 T03 的 gate 144=110same+34noise+0reg 与 axe all60 0/60/504、variants48 0/48/411 仍为最近结构门禁
