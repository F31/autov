# V096-T01 真实 ENOSPC 草稿保存验收（2026-12-24）

## 结论

**通过（补证）**：在管理员创建的 64MB 隔离 VHD `T:`（NTFS，卷标 AUTOVT01）上，以真实桌面 Host/desktop 完成了磁盘满故障注入：

- 正常草稿保存基线 seq1
- 填满卷至 8192 字节可用后，真实 UI 自动保存失败；输入保留在 textarea，本机恢复副本也保留新文本
- 空间恢复后同一文本点“保存草稿”成功，draft seq1→2
- Host 持久 draft.text 正确，head / aggregate_version 未变
- 重启隔离 Host/desktop 后草稿仍读回
- 失败尝试没有留下新的已提交 draft sequence（仍 seq1）；没有部分提交

此前已存在的 T01 证据（真实 GUI 自动保存回执、草稿重启恢复、A/B 项目隔离、回执丢失/切换竞争 Node 测试）不受影响。

## 环境

- 管理员 VHD：`E:\projects\autov\target\t01-disk-full\t01-vhd.vhd`
- 盘符 `T:`，NTFS，卷标 `AUTOVT01`，总 66,990,656 bytes
- 隔离 workspace：`T:\ws`（从 demo workspace 复制，0.8MB；后续只操作隔离卷）
- Host 21000 / desktop 600（测试中重启为 Host 15208 / desktop 14556）
- 克隆时 demo 当前项目 `r4-remove-scene-undo-acceptance`，head `rev-c2ec35622c31-25`，aggregate 25

## 步骤与证据

### 1. 正常保存

左栏切“草稿”tab，设置 `[data-focus-key="draft.input"]`：

```
T01 磁盘满验证输入 · 正常保存基线
```

350ms debounce 后真实保存成功：draft `draft-ad8c889436826c235dc7ba21` **序号1**，面板显示“已保存 / 草稿已存本机·未采用”。

### 2. 填满真实 NTFS 卷

- 初始可用 52,805,632 bytes
- `fsutil file createnew T:\t01-filler.bin` → 可用 262,144
- `fsutil file createnew T:\t01-filler-2.bin` → 可用 **8,192 bytes**

### 3. 触发真实 ENOSPC

通过 UI 输入：

```
T01 磁盘满时的新输入 · 应保留
```

1.8 秒后（debounce + Host 失败回执）：

- 仍显示草稿序号 **1**
- UI 显示：**“保存失败；输入内容仍保留在本机”**
- 说明：**“本机存储空间或数据库暂时不可写；你的输入仍保留可复制，请释放空间或稍后重试。”**
- textarea 的 value 仍是新文本
- localStorage 恢复副本保留：
  - key `autov.recovery.v1:local-user:r4-remove-scene-undo-acceptance:script:project_root`
  - text `T01 磁盘满时的新输入 · 应保留`
  - baseRevisionId `rev-c2ec35622c31-25`
- 此时 CLI `autov --workspace T:\ws project list` 也返回 `database` / `configure sqlite pragmas: disk I/O error`，证明是真实 SQLite 磁盘 I/O 失败而非伪造 UI 错。

### 4. 释放空间并重试

删除两个 filler 文件 → 可用恢复 52,805,632 bytes。点击真实“保存草稿”按钮：

- draft **序号 2**
- 面板显示“已保存 / 草稿已存本机·未采用”
- textarea 仍是新文本
- 恢复副本 key 清空

CLI（`--actor local-user`）：

```
response=editing_drafts, count=1
seq=2, kind=script, text=T01 磁盘满时的新输入 · 应保留,
base_revision_id=rev-c2ec35622c31-25
project get: head=rev-c2ec35622c31-25, aggregate_version=25
```

### 5. 重启恢复

重启隔离 Host/desktop 后（Host 15208 / desktop 14556）打开草稿 tab：

- `[data-focus-key="draft.input"]` value 仍为 `T01 磁盘满时的新输入 · 应保留`
- 面板显示：1 份草稿，`draft-ad8c889436826c235dc7ba21 · 序号 2`，“已保存 / 草稿已存本机·未采用”

## 结论 / 验收

- T01 此前唯一缺口“真实桌面磁盘满故障注入”已由真实 Host + NTFS ENOSPC 验证补齐
- V096-T01 更新为 **通过（2026-12-24 补证）**
- **15.4 仍未勾选**：剩余 V096-T07 真实 asset fixture/trusted CONFIRM 等未完成
- 未修改产品源码、未修改 demo workspace（只操作 T:\ws）
- 证据：`reports/evidence/2026-12-24-v096-t01/observed.json`

## 环境清理

- 测试应用停止后，demo Host/desktop 已恢复（见本轮最终状态）
- `T:` 仍挂载着 64MB VHD（可用；若要移除，用管理员 `Dismount-DiskImage -ImagePath E:\projects\autov\target\t01-disk-full\t01-vhd.vhd`，不会影响 demo 数据）
- 本次管理员脚本结果：`OK 2026-12-24T08:33:25.3939654+08:00 vhd=... drive=T`
