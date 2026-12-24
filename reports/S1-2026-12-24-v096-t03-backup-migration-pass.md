# V096-T03 备份恢复 / 旧库迁移 / 生命周期补证（2026-12-24）

## 结论

**通过（2026-12-24 补证）**。结合本轮回收站 UI 切片、预编译合同测试、真实 CLI backup/restore 与 named-version restore，V096-T03 验收项“命名版本副本、归档/回收站、旧库迁移、备份恢复无静默丢失”均有证据。

## 合同测试（预编译 12/23 测试二进制，源未变）

| 测试集 | 结果 | 覆盖 |
|---|---:|---|
| `project_backup_contract` | **1 passed** | backup 含 state/history/named versions/选定 draft/origin；恢复副本；**restore 不复制 approval grants**（插入 1 个 Export grant 后源 grant 数仍 1） |
| `project_lifecycle_contract` | **5 passed** | active job 与 `RemoteOperationState::Unknown` 阻断 recycle；归档只读/新 production 拒绝；named version restore 独立副本 + 源 head/name/version 不变；head 引用复验；metadata CAS |
| `offline_migration`（两份 test binary） | **各 2 passed** | v15 workspace 先备份再升级当前基线；失败迁移回滚并保留备份（无静默丢失） |

日志：`reports/evidence/2026-12-24-v096-t03/`。

## 真实 CLI 备份 / 恢复 E2E（T:\ws）

### 源：R4真实验收-20261221

- project `project-1797821123512`
- state active，head `rev-a8fc2c4f5ffd-11`，aggregate 11
- 1 个命名版本 `送审前-验收-20261221`（revision `rev-a8fc2c4f5ffd-6`）
- 1 个 script draft `draft-4b7432e2453928b97c63fd2e`
- `project backup --output T:\t03-backup.json` → 27,502 bytes
- 未带 `--draft` 的恢复副本：1 named version、0 drafts（符合请求范围）
- **带 `--draft` 再备份** → 27,905 bytes，`restore-backup --id r4-t03-backup-restored-draft --name 'T03备份恢复副本含草稿'` 成功：
  - 新 project id `r4-t03-backup-restored-draft`，state active，head `rev-9203513249c7-11`，aggregate 11
  - 1 named version、1 draft
  - restored draft text = 源 draft text = `窗口B二轮并发草稿`
  - origin `source_kind=backup`, `source_project_id=project-1797821123512`, `source_head_revision_id=rev-a8fc2c4f5ffd-11`
- 源项目 `project get` 前后字节 SHA 相同；源 versions/drafts 列表前后 hash 相同
- 无 named version 的备份也被验证，但最终保留写证据的含 draft 路径

### 源：带真实交付的 r4-remove-scene-undo-acceptance

- 源：head `rev-c2ec35622c31-25`，aggregate 25；1 条 acceptance report `acceptance-job-76d1f28c7eb6dc1d88423053`；1 draft
- 用 CLI 建命名版本 `T03-20261224-交付不变`（revision rev-c2ec35622c31-25）→ 恢复为独立副本 `r4-t03-named-delivery-copy`（name T03交付不变副本）
- restore-version 前后源：
  - delivery (acceptance_reports) 列表 hash **相同**
  - drafts 列表 hash **相同**
  - head/aggregate **仍 25**
- 证明“命名后继续改稿，原项目/旧稿/交付不变”真实路径

## 与回收站 UI 切片的合并

- 真实 GUI：进行中→已归档→移入回收站→回收站筛选可见→还原→进行中
- 归档继续编辑：草稿保存被 Host 拒绝，输入保留；随后还原
- 详见 `reports/S1-2026-12-24-v096-t03-project-recycle-ui.md`

## 结论 / 限制

- V096-T03 更新为 **通过（2026-12-24 补证）**
- **15.4 仍未勾选**：剩余 T04/T06/T07 等；本轮未把 T03 通过扩大为 15.4 通过
- R4-UI-34 真实预览仍无 Host preview/frame 合同，保持 blocked
- 未改产品源码；只在隔离 T:\ws 写测试项目/备份；demo 数据未改
- 回归门禁沿用上一提交：Node 249、OpenSpec 8、axe 0、视觉 gate 通过（T03 UI 切片详见其回执）
