# T04/T07 受信本地资产导入执行 + T07 通过补证（2026-12-24）

## 结论

- **V096-T07 → 通过（2026-12-24 补证）**：真实 asset + image layer 产生真实 `asset.production_representation` layer issue，真机检查面板显示计数/目标/缺证据，点击定位选中 `layer-t07-image`，复查显示“问题仍存在”；恢复 Original representation 后重查该 issue 清除。
- **V096-T04 补齐真实导入/共享可见/attach + 真缩略图 live**，但仍**未整体通过**：同名异内容、未授权/越权、撤权与保留根等剩余路径未在本轮全部重验。
- **R4-UI-34 的 live `<img>` 证据已补齐**：素材卡 `img.asset-thumbnail` 实际加载 160×90，src 指向真实 Thumbnail representation hash；renderer 场景帧预览仍 blocked。

## 受信导入（用户 CONFIRM 后）

- 用户在交互式 PowerShell 确认：
  - Import plan **plan-265b24c77a944f50083e8dd2**
  - Plan hash `265b24c77a944f50083e8dd2625194550e72918cd45d3b6d16e91bfdc0beb2a5`
  - 合成 fixture `reports/evidence/2026-12-24-v096-t04-t07/trusted-import-fixture.png`
- `autov start --plan plan-265b… --actor local-user --key t04-t07-synthetic-fixture-import-20261224 --no-wait`
  - Job **job-6849b59aca6ddd314da71eb5**
  - queued → succeeded / import report ready
- ImportReport：import **import-782a564034e25d449ca3a485**
  - asset **asset-28b8204a4f76dd3c7ea98eb2**
  - `image/png`，600 bytes，content_hash `cec48ba26959f7c76dd35d10603fee185612a4a29c8b4e433122f42cd117ec99`
  - rights: `status=declared`，access/use declared；commercial/distribution unknown
  - format_report thumbnail_generated **true**
- `asset get` 两条 representation：
  - original：`asset-28b8…-original`，hash cec48…，artifact null
  - thumbnail：`asset-28b8…-thumbnail-0`，artifact `artifact-cf475d47c23c1b877ad7f7aa`，hash `8f67a36976d2dee25080f21f7c188dfd49f7d41d3254fb8d95b3f4a8ae650fc9`

## R4-UI-34 live 缩略图

真机 T:\ws 的素材库：asset 卡显示 `img.asset-thumbnail`：

- `complete=true`
- `naturalWidth=160`，`naturalHeight=90`
- src `http://autov-media.localhost/8f67a36976d2dee25080f21f7c188dfd49f7d41d3254fb8d95b3f4a8ae650fc9`
- alt `素材缩略图：trusted-import-fixture.png`
- 视觉容器 `asset-visual image has-thumbnail`，`aria-hidden=null`
- 不再只是色块 fallback

## T04 attach

- `autov asset attach --project r4-t03-recycle-ui --asset asset-28b8… --hash cec48… --purpose editing --key t04-attach-synthetic-fixture --actor local-user` → **created=true**
- reference **assetref-403dd9e6bc87fcff8a1bf85e**，access_scope=workspace，purpose=editing
- 仍未完整验证：同名异内容、另一项目越权、撤权后引用行为、保留根/GC。

## T07 真实 layer issue

在隔离 `T:\ws` 的项目 `r4-t03-recycle-ui`：

1. 用真实 `autov apply` 在 Rev1 上执行 add_scene + add_layer(image)（asset 引用 original hash）：
   - scene `scene-t07-asset`
   - layer `layer-t07-image`（ImageLayer 160×90）
   - 新 head **rev-908de1783416-2**，agg 2
2. 为模拟“该 asset 缺失 production-ready representation”（正常 import 总会生成 Original），停 Host → sqlite backup → 临时删除 isolated DB 中 `asset-28b8…-original` 行 → 重启。**这是 isolated fixture，非产品数据。**
3. `checks list` 立即产生真实 issue：
   - issue **issue-7fb11225a73169f1ee4fdaee**
   - rule_id **asset.production_representation**
   - rule_version v096-check-v1
   - scope assets / phase pre_production / severity **error**
   - target `kind=layer` → `rev-908de1783416-2` / `scene-t07-asset` / `layer-t07-image`
   - message `image layer layer-t07-image has no production-ready Original or Mezzanine representation`
   - evidence_refs `[cec48…]`，**missing_evidence=true**
4. 真机检查抽屉显示：
   - “发现阻断问题 1 个问题 / 错误 1 / 阻断 1”
   - 错误 asset.production_representation / 图层 layer-t07-image / “缺少来源证据” / 证据引用 1 条
   - 另有独立的 `draft.base_stale` 草稿预检警告（base rev1 vs head rev2）
5. 点击 **定位** → `layer-tree-row is-selected` “图像 layer-t07-image”；`preview-layer image`；inspector “当前编辑 / 对象属性 / 对象 layer-t07-image”
6. 点击 **复查此项** → “复查结果：问题仍存在”
7. 停 Host → 重新插入 original representation（hash 恢复）→ 重启：
   - `checks list` issues **0**，stale=false
   - 真机刷新检查 → 主计数 0，无 asset.production_representation issue；仍保留独立 draft.base_stale 警告（草稿还是基于旧 head，不能当作 resolved）

## 验收

- **T07 通过**：真实 GUI 的 layer 目标 issue → 定位选中 → 复查仍存在 → 恢复表示后清除；计数/清单/缺证据/草稿预检分离均有证据。
- **T04 保持部分**：本轮完成真实导入、workspace shared、editing attach、真缩略图；其余权限/同名/撤权/保留根仍缺。
- 15.4 仍未勾选。
- Node 249 / OpenSpec 8；构建沿用 `1a426d65…`（本轮无源码变更）
- 测试结束恢复 demo Host **8196** / desktop **54228**

## 证据

- `reports/evidence/2026-12-24-v096-t04-t07/trusted-import-fixture.png`
- `reports/evidence/2026-12-24-v096-t04-t07/trusted-import-report.json`
- `reports/evidence/2026-12-24-v096-t04-t07/asset-detail.json`
- `reports/evidence/2026-12-24-v096-t04-t07/t07-checks-after-remove.json`
- `reports/evidence/2026-12-24-v096-t04-t07/t07-checks-after-restore.json`
- `target/t07-before-representation-removal.db`（回滚备份，未提交；T:\ws 已恢复）
