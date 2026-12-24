# V096-T04 共享 / 越权 / 撤权 / 回收根 真机实测（2026-12-24）

## 结论

- 本轮在隔离 `T:\ws` 对真实受信导入 asset `asset-28b8204a4f76dd3c7ea98eb2` 完成：
  - 两项目引用同一资产
  - 删除第二项目单方引用，第一项目引用仍保留
  - 项目私有 scope 后，另一项目搜索不可见且新 attach 被拒 `authorization_required / asset_not_in_project_scope`
  - 恢复 workspace scope 后可见；`asset revoke` 后 rights=rejected、search=0、check 出现 `asset.revoked`
  - GC preview 前后 root_hashes 均 6，original hash 仍在 root_hashes、不在候选删除
- **T04 仍保持部分证据，未整体通过**：**同名异内容**还需第二次受信导入确认；清缓存/完整交付保留根场景未全复验。
- 所有 T04 操作前用 SQLite backup 保存 `target/t04-before-access-tests.db`；测试结束后已恢复该快照（避免把 revoke/scope 修改留在测试 workspace）。

## 1. 两项目同资产 + 单方 detach

- p1 = `r4-t03-recycle-ui` 此前有 editing attach ref `assetref-403d…`
- p2 = `r4-remove-scene-undo-acceptance` attach 同一 asset（editing）：
  - `asset_attached`, `created=true`
  - ref `assetref-91fe09d8061cdaa422844a65`
- p1/p2 的 `asset project` 各 1 条
- 从 p2 detach 成功 `asset_detached`：
  - p1 `asset project` 仍 1
  - p2 变 0
  - 结论：删除单方引用不会删另一项目的引用/资产

## 2. 项目私有 scope → 越权新使用被拒

- `asset scope --asset asset-28b8… --scope project --project r4-t03-recycle-ui`
  - response `asset_access` scope=project owner_project_id=r4-t03-recycle-ui
- `asset search --project r4-remove-scene-undo-acceptance` → **0**
- `asset attach --project r4-remove-scene-undo-acceptance --asset asset-28b8… --hash cec48… --purpose editing --key t04-cross-project-denied --actor local-user`
  - exit 1
  - `authorization_required`
  - message `asset asset-28b8… is restricted to another project`
  - details `reason=asset_not_in_project_scope`
- `asset scope --asset ... --scope workspace` 恢复后，p2 search 回 1

## 3. 撤权 + GC 保留根

- `asset revoke --asset asset-28b8… --actor local-user` → `asset_revoked`
  - rights.status **rejected**
  - access_right / use_right **rejected**
- `asset search --project r4-t03-recycle-ui` → 0
- `checks list --project r4-t03-recycle-ui --actor local-user` → 1 issue：
  - rule `asset.revoked` / severity error / message `asset asset-28b8… access was revoked`
- `content gc-preview` before revoke（含 p1 editing 引用 + 当前 layer）
  - `root_hashes` 6
  - original hash `cec48…` in root_hashes = true，candidate_blobs = false
  - candidate_artifacts 3、candidate_representations 1、candidate_blobs 3
- 撤权后 gc-preview：
  - root_hashes **仍 6**
  - original `cec48…` 仍 in root_hashes / not candidate
  - candidate 计数相同
  - => revoke 未让仍被引用的 asset 变为 GC 候选；根集保持完整

## 4. 同名异内容（待用户第二次 CONFIRM）

第二个 fixture：

- `reports/evidence/2026-12-24-v096-t04-t07/same-name/trusted-import-fixture.png`
- 与第一个 fixture **同名但内容不同**：120×80，666 bytes，SHA-256 `886F6A31E45E0A27E5C3CF0CF8170A70D2BF97F41F419F85F65FDA6705FE55D8`
- 需用户在新的交互式终端再次确认访问/使用权利后，`autov start` 导入，再验证两个同名 asset 不同 content hash、不会串用。

命令（待用户执行 CONFIRM）：

```powershell
& 'E:\projects\autov\dist\autov-0.1.0-x86_64-pc-windows-msvc\bin\autov-approve.exe' --workspace 'T:\ws' import-file --path 'E:\projects\autov\reports\evidence\2026-12-24-v096-t04-t07\same-name\trusted-import-fixture.png' --purpose import_for_editing --max-bytes 1048576 --declarant 'lead synthetic same-name fixture (no third-party content)'
```

## 状态

- 无产品源码改动；全部为隔离 workspace + CLI/DB fixture
- Node 249 / OpenSpec 8；当前运行 build 仍 `1a426d65…`
- 测试结束恢复 T04 前 DB 快照（scope workspace、Original representation 正常、asset refs 原状），随后切回 demo
- 证据：`reports/evidence/2026-12-24-v096-t04-t07/t04-*.out/json`（含 scope/search/attach/detach/revoke/gc preview）
