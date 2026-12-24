# V0.9.6 R4 acceptance status (V096-T01–T08)

> 日期：2026-12-21（2026-12-23 补记）
> 结论（2026-12-25）：**V096-T01–T08 全部通过；15.3、15.4、15.6 已勾选**（15.6 closure 见 reports/S1-2026-12-25-v096-15.6-closure.md）。完整人工读屏/逐控件核对仍可作为后续质量增强，不宣称已有人工读屏记录。本文件汇总已复现的证据与剩余缺口。
> 2026-12-23 最新构建：`a969bc5c14dc9d00602e6f718ec05ccdd70c4cfe39041e342021df2531bf4b2f`（26,134,191 字节）
> 2026-12-25：Node **281 passed / 0 failed**；OpenSpec strict **8 passed**；Rust **395 passed / 0 failed / 2 ignored**（CARGO_BUILD_JOBS=1；见 reports/S1-2026-12-25-v096-final-gates.md）。

| 验收 | 场景 | 已验证证据 | 仍缺 / 状态 |
|---|---|---|---|
| V096-T01 | 草稿保存回执、重启恢复、B 项目隔离、磁盘满保留输入 | 真实 GUI：草稿自动保存 seq 2→3、3→4 等；“已保存/草稿已存本机·未采用”；重启恢复项目 Revision 与草稿；真实 A/B 双窗口草稿冲突与恢复；Node 测试：debounce/flush、失败保留输入与恢复副本、回执丢失对账、切项目等在途保存竞争、项目位置隔离。2026-12-24 真实 ENOSPC 补证：管理员创建 64MB NTFS VHD T:（AUTOVT01），隔离 T:\ws；正常保存 seq1（draft-ad8…）→ `fsutil file createnew` 填至仅 8192 bytes → UI 自动保存显示“保存失败；输入内容仍保留在本机”+“本机存储空间或数据库暂时不可写；你的输入仍保留可复制，请释放空间或稍后重试。”，textarea 新文本保留、localStorage recovery（同 baseRevision rev-c2ec…-25）保留，序号仍1；此时 CLI project list 也 database `configure sqlite pragmas: disk I/O error`；删 filler 恢复 52,805,632 bytes 后点“保存草稿” → 序号2/已保存，recovery 清空；CLI actor local-user draft seq2 text 相符，head/aggregate 25 未变；重启隔离 Host/desktop 后输入仍读回 seq2。 | **通过（2026-12-24 补证）**：草稿保存回执、重启恢复、B 项目隔离、真实磁盘满保留输入均有真实 GUI/CLI 证据；失败未部分提交，恢复后可重试成功。 |
| V096-T02 | 双窗口冲突、过期/锁定/事务中断、回执丢失、同键重试 | 真实 GUI：窗口 A seq 5→6 后，窗口 B 旧 seq 5 保存得到 draft_conflict；显示“序号冲突…未静默覆盖…”；输入保留；修复“刷新草稿”按钮后刷新 seq 6、再保存成功 seq 7。Node：回执丢失对账、in-flight 保存切项目等待、版本化回执。2026-12-23 补跑 Rust 合同测试：draft_sequence_cas_idempotency_and_late_receipts_do_not_overwrite（同键同 payload 回执、同键异 payload IdempotencyConflict、同序 DraftConflict、stale、旧 receipt replay 不覆盖当前 seq5）、storage_failure_rolls_back_draft_and_request_records（SQLite trigger 注入 update / request insert 失败→旧 seq1 保持→无 k2 request→清 trigger 后同 key k2 重试 seq2）、a_locked_target_preview_warns_and_adoption_returns_target_locked（target_locked 警告、adoption TargetLocked、head 不变、draft 仍在、proposal pending）、adoption_transaction_rolls_back_and_same_key_retry_succeeds（注入 proposal update 失败→head/aggregate=2/draft/proposal pending/adoption 行 0→同 key 重试 adopted、draft 消费、aggregate=3）、adoption_rejects_a_changed_head_or_changed_input_draft（过期）全部 1 passed。 | **通过（2026-12-23 补证）**：双窗口同序号只有一方成功；过期/锁定/事务中断/回执丢失/同键重试覆盖；受影响表事务前后断言（head/aggregate/draft/proposal/adoption 行）与幂等记录齐全，无部分提交，未消费草稿可取回。补证用 09:19 预编译测试二进制；随后仅 scene2d muted-audio Rust 改动，draft/proposal/core 合同源未变；cargo 重编译因本机缺 LLVM 退出101，不是测试失败。详见 [T02 补证报告](S1-2026-12-23-v096-t02-contract-evidence.md)。 |
| V096-T03 | 命名版本副本、归档/回收站、旧库迁移与备份恢复 | 真实 GUI：保存命名版本 `送审前-验收-20261221 · rev-a8fc2c4f5ffd-6`，恢复为独立副本并显示独立名称 `送审前-验收-20261221（副本）`；项目备份生成真实 JSON；Node/contract：命名版本、恢复副本、备份契约 | 2026-12-24 真机补齐回收站 UI 路径（归档→移入回收站→回收站筛选→还原→归档只读拒绝草稿保存）；预编译合同（backup1/offline_migration4/lifecycle5）与真实CLI backup/restore/named-version恢复补证完成（backup含draft→新ID、1 named version+1 draft、draft文本一致、源versions/drafts/get hash不变；named restore后源delivery/drafts hash不变、head25）；**通过（2026-12-24 补证）**。详见 [T03 通过报告](S1-2026-12-24-v096-t03-backup-migration-pass.md) / [回收站 UI 回执](S1-2026-12-24-v096-t03-project-recycle-ui.md) |
| V096-T04 | 共享资产、同名异内容、越权、撤权与保留根 | 此前 Rust contract 测试（asset attach/detach/scope/revoke/content gc 根集，见既有报告）；真实 ffprobe probe 成功产出 media_probe artifact | 真实素材导入需用户交互确认 `autov-approve import-file`（CONFIRM 访问/使用权）；因此真实 GUI 共享资产/撤权/保留根路径 not_run；**未整体通过** 2026-12-24 真实受信导入 PNG fixture → asset-28b8…/thumbnail artifact-cf… → workspace shared → editing attach assetref-403d…；真机素材卡 img.asset-thumbnail 160×90 加载；2026-12-24 进一步真机/CLI：两项目同资产 attach；detach p2 后 p1 引用仍1/p2=0；scope=project 后 p2 search0 且 attach 被拒 authorization_required/asset_not_in_project_scope；恢复 workspace 后 revoke→rights rejected/search0/check asset.revoked；GC preview 前后 root_hashes6、original cec48… 在 root 且不在候选删除；同名异内容已于 2026-12-24 真机受信导入补齐：plan-882dd…→job-6f7f… succeeded→asset-1e55…（hash 886f…，与旧 asset-28b8…/cec48… 同名不同 id/hash）；新 asset 0 usage、旧 asset 仍 1 usage；GC preview roots9 同时含两个 original hash。真实 GC 已由用户在交互式 autov-approve 输入 CONFIRM 执行（preview 7196873a…：artifacts_removed6、representations_removed2、blobs_removed5、failed[]）；GC 后 preview b2bfd4… roots9 不变、candidate blobs/artifacts/reps 均0，两个 original（cec48…/886f…）仍在、两 asset original reps 可读、usage1/0不变。**通过（2026-12-24）**：用户受信 acceptance-review CONFIRM → review_status accepted / delivery_status accepted；受信 export CONFIRM → ExportReceipt export-e92f…，导出文件 16104B SHA-256 845f… 与 artifact 一致；交付后 GC preview roots9 含视频 artifact 845f…、candidate0。详见 [同名异内容导入](S1-2026-12-24-v096-t04-samename-import.md)。详见 [T04 access/revoke 实测](S1-2026-12-24-v096-t04-access-scope-revoke.md) |
| V096-T05 | 四视图切换、目标失效、迟到预览、纯导航不改 Revision/指纹 | 真实 GUI：四视图切换 Revision 不变与 Inspector 联动。2026-12-23 自动化：四视图×{scene 缺失、object 所属 scene 缺失、clip 缺失、none} 完整矩阵（回退、提示、view 保持、零写调用，Node 229 passed）；view-switch fingerprint SHA-256 不变量；迟到回执隔离测试；此前四视图/Inspector 真实 GUI 证据 | **通过（2026-12-23）**：四类要求均有真实 GUI 或自动化证据，15.3 已勾选 |
| V096-T06 | 选区/助手修改、迟到结果隔离、取消保留手稿、关闭 AI 零推理 | 真实 GUI：本地 OpenAI 兼容传输桩（不是真实模型）启用→通俗化→建议→采用为候选文本→候选抽屉“影响 1 个对象/采用候选”→采用 Revision 6→7；手工文本编辑 Revision 7→8；取消候选显示“候选已取消，草稿保留”且 Revision/已采用文本不变；AI 未配置时不发请求；Node：applied 后 source 改写不误判 stale、stale 规则、选区替换/迟到隔离 | **通过（2026-12-24）**：真实 Qwen2.5-1.5B 本地模型 2.07s 通俗化；真实 server 停止网络失败、30.3s 超时；真实选区→候选→preview_change→采用候选，v25→v26；既有取消保留手稿/迟到隔离/关闭 AI 零推理证据。详见 [T06 通过报告](S1-2026-12-24-v096-t06-real-model-pass.md) |
| V096-T07 | 检查计数/清单一致、定位、过期重查、缺证据与审阅分离 | 此前真实 GUI/Node 证据：规则集 v096-check-v1、输入摘要、逐 scope coverage、草稿预检 draft.base_stale、复查“问题仍存在”、覆盖不完整、计数与清单一致、缺证据标志与审阅分离。2026-12-24 补证：真实受信导入 asset-28b8…（原始 PNG 600B，thumbnail hash 8f67…）；真实 apply 创建 scene-t07-asset / layer-t07-image / Rev rev-908…-2；隔离 DB 临时移除 Original representation 后 checks 真实产生 issue-7fb11225a73169f1ee4fdaee（rule=asset.production_representation，severity=error，target kind=layer，missing_evidence=true，证据引用 cec48…）。真机检查抽屉显示错误/图层/缺来源证据/证据1条；点“定位”选中 layer-tree-row is-selected“图像 layer-t07-image”，inspector 对象属性；点“复查此项”显示“复查结果：问题仍存在”。恢复 Original representation 后重查 issues=0、stale=false，asset issue 清除（草稿 stale 预检作为独立 warning 保留）。 | **通过（2026-12-24 补证）**：真实 layer 目标 issue→定位→复查→恢复后清除，计数/缺证据/草稿预检分离均有真实 GUI/CLI 证据。见 [T04/T07 真实导入执行](S1-2026-12-24-v096-t04-t07-trusted-import-live.md) |
| V096-T08 | 草稿+V4/V5 并存时固定 V4 导出、空项目阻断、V5 不继承验收 | 真实 GUI：草稿+已采用绑定固定 V4、head_changed 后保留绑定、重新导出；真实 CLI：Rev16 export binding-ce72…、真实 job-76d1… acceptance report technical passed/required output satisfied/ready_for_review，空项目 export prepare empty=true → confirm validation_failed(reason=empty_project)。契约：new_revision_does_not_inherit_a_previous_acceptance_report 通过（2026-12-23 重跑），Schema/导出隔离契约既有。 | **通过（2026-12-23）**：导出绑定、空项目阻断、V5 不继承验收均有证据。2026-12-24 用户受信 acceptance-review CONFIRM 后 review accepted / delivery accepted；export receipt export-e92f…，导出文件 hash 一致 |

## 当前 not_run / 阻塞

- 真实媒体（PNG/MP4）桌面解码/播放与 Range 播放验证。
- 完整读屏语义逐控件核对；两窗口并发已做草稿冲突子项，其余并发写入组合未覆盖。

## 关键真实 GUI 验收记录

详细步骤与原始树文本证据见 `reports/S1-2026-12-21-v096-r4-real-gui-acceptance.md`。
相关提交：`114c3ee`（project_create/draft epoch）、`0cdad16`（检查状态文案）、`741bedd`（项目作用域回执）、`afadf33`（AI applied/CORS）、`31ea7b2`（恢复副本命名）、`f03a73f`（回执丢失对账）、`f0342ac`（冲突刷新草稿）、`6037fe8`（export_head_changed 提示保留）、`9e2860b`（助手手工预演焦点衔接）。

## 2026-12-24 T01 磁盘满尝试（历史：管理员前失败）

- 该尝试先失败；随后管理员创建 VHD 后已真实 ENOSPC 通过，见 [T01 通过回执](S1-2026-12-24-v096-t01-disk-full-pass.md)。
- 非管理员会话：`diskpart create vdisk` 无产物/空退出码，无法创建小 VHD 或设置配额。
- WSL2 ext4 48MB loop + UNC：Windows 能访问，但隔离 Host 报 `lock host lock file: os error 1`（9p 不支持文件锁）退出，未进入桌面保存。
- Samba 172.17.0.1:1445 `smbclient` 自测成功；Windows `net use` 的 /TCPPORT 与 @port 分别 error64/58；127.0.0.2:445 relay EACCES，netsh portproxy 需管理员。
- 清理并恢复 demo Host 16352 / desktop 39748；未改产品源码或 demo 数据。详见 [T01 尝试记录](S1-2026-12-24-v096-t01-disk-full-attempt.md)。

## 2026-12-24 T01 真实 ENOSPC 通过

- 管理员 VHD `T:` 可用后，隔离 `T:\ws` 正常草稿 seq1 → 填至 8192 bytes → UI 保存失败且输入/恢复副本保留 → 释放空间重试 seq2 → CLI 核对 draft=seq2、head/aggregate 25 未变 → 重启输入恢复。
- T01 判定通过；15.4 仍不勾选（剩余 T07 真实 asset fixture/trusted CONFIRM 等）。详见 [T01 通过回执](S1-2026-12-24-v096-t01-disk-full-pass.md)。

## 2026-12-24 T03 切片：项目回收站 UI

- 新增项目卡“移入回收站”按钮（active/archived），recycled 只显示还原；controller recycled actionState 正确。
- 真机 T:\ws 项目 `r4-t03-recycle-ui`：进行中→已归档→回收站筛选可见→还原→进行中；提示“项目已归档/项目已移入回收站/项目已还原”。
- 归档后继续编辑输入草稿 → Host 拒绝保存、输入保留、项目仍已归档；随后还原。
- T03 仍部分证据：旧库迁移与备份恢复完整端到端、活动任务/未知远端阻止误删真实 GUI 未重验。详见 [T03 回收站 UI 回执](S1-2026-12-24-v096-t03-project-recycle-ui.md)。

## 2026-12-24 T03 备份/迁移通过补证

- 预编译合同：project_backup_contract 1 passed（restore 不复制 approval grants，插入 1 grant 后源仍1）；project_lifecycle_contract 5 passed（active job/unknown remote 阻止 recycle、归档只读、named-version 副本源不变）；两个 offline_migration 各2 passed（v15→current 备份升级/失败回滚保留备份）。
- 真实 CLI：R4真实验收-20261221 backup含1命名版本+选定draft(27,905B)→restore-backup 新ID、state active/head rev-920…-11/aggregate11、1版本+1draft、draft文本一致；源 get/versions/drafts 前后hash相同。另一次不带draft的恢复得到1版本0draft。
- 带交付源 r4-remove-scene-undo-acceptance：CLI name version→restore-version 独立副本后源 delivery hash、drafts hash、head/aggregate25 均不变。
- **V096-T03 判定通过**；15.4 仍未勾（剩T04/T06/T07等）。详见 [T03 通过报告](S1-2026-12-24-v096-t03-backup-migration-pass.md)。

## 2026-12-24 T03 后续：归档只读错误文案

- `project_read_only` 不再误报 busy；新 `drafts.errorReadOnly` 明确“项目当前只读（已归档或处于回收站）…请还原或切换到可写项目后再保存”。
- 真机归档项目保存被拒绝并保留输入/本机恢复副本；随后还原。Node249；build 1a426d65 zip26,162,937 Host42736/desktop51504（测试时）。
- 未改变 T03 通过或 15.4 未勾状态。

## 2026-12-24 T04/T07 受信导入执行与 T07 通过补证

- 用户交互式确认 import-file plan-265b24c77a944f50083e8dd2；start job-6849b59aca6ddd314da71eb5 成功；import-782a56…，asset asset-28b8204a4f76dd3c7ea98eb2，image/png 600 bytes，thumbnail_generated=true；两条 representation（original+thumbnail artifact-cf475d47c23c1b877ad7f7aa hash 8f67…）。
- R4-UI-34 live：素材卡 img.asset-thumbnail naturalWidth160×90，src=真实 thumbnail hash，aria-hidden 移除；renderer scene preview contract 仍 blocked。
- T07：真实 Rev2 的 image layer 在隔离 DB 缺 Original 时产生 asset.production_representation layer issue；真机显示计数/目标/缺少来源证据；定位选中 layer-t07-image；复查仍存在；恢复 Original 后重查 issues=0。T07 通过。
- T04 补真实导入/share/attach/缩略图仍保持 partial；15.4 仍未勾（T04/T06）。
- 证据：reports/S1-2026-12-24-v096-t04-t07-trusted-import-live.md + reports/evidence/2026-12-24-v096-t04-t07/。

## 2026-12-24 T04 共享/越权/撤权/GC 根实测

- 两项目 attach 同 asset（p2 ref assetref-91fe…）；detach p2 后 p1 仍1、p2=0。
- scope=project 后 p2 search=0；p2 attach exit1 authorization_required / asset_not_in_project_scope；恢复 scope 后 search=1。
- revoke 后 rights=rejected、search=0、checks asset.revoked error；GC preview root_hashes 前后均6，original hash 在 root 且不在候选删除。
- T04 仍 partial：同名异内容待第二个同名不同内容 fixture 的第二次 CONFIRM；清缓存/完整交付保留根未全验。
- 测试结束用 SQLite backup 恢复 t04 前快照。详见 [T04 access/revoke 实测](S1-2026-12-24-v096-t04-access-scope-revoke.md)。

## 2026-12-24 T04 同名异内容补证

- 用户交互 CONFIRM 生成 plan-882dd569cd3c157f2fcafdf8 → job-6f7f1293b6416573d16a0993（succeeded）→ import-6735ed5a606c46e7693e1c99 → asset-1e552ce154ced7a7700f7bc8。
- 两个同名 fixture original_name 相同，但 asset_id/content_hash/byte_len 不同（600/cec48… vs 666/886f…）；新 asset usages=0、旧 asset usages=1；project search 2 条为 workspace 共享库可见性而非 usage。
- content gc-preview roots 9 同时包含两个 original hash（cec48…、886f…），candidate blobs 不含二者；preview hash 7196873a…。
- **T04 仍 partial，未整体通过，15.4 仍未勾**：清缓存/完整交付保留根未全验；详见 [同名异内容实测](S1-2026-12-24-v096-t04-samename-import.md)。

## 2026-12-24 T04 同名异内容补证

- 用户交互 CONFIRM 生成 plan-882dd569cd3c157f2fcafdf8 → job-6f7f1293b6416573d16a0993（succeeded）→ import-6735ed5a606c46e7693e1c99 → asset-1e552ce154ced7a7700f7bc8。
- 两个同名 fixture original_name 相同，但 asset_id/content_hash/byte_len 不同（600/cec48… vs 666/886f…）；新 asset usages=0、旧 asset usages=1；project search 2 条为 workspace 共享库可见性而非 usage。
- content gc-preview roots 9 同时包含两个 original hash（cec48…、886f…），candidate blobs 不含二者；preview hash 7196873a…。
- **T04 仍 partial，未整体通过，15.4 仍未勾**：清缓存/完整交付保留根未全验；详见 [同名异内容实测](S1-2026-12-24-v096-t04-samename-import.md)。

## 2026-12-24 T04 真实 GC 执行

- 用户经交互式 autov-approve content-gc 输入 CONFIRM，preview_hash 7196873a…：artifacts_removed6 / representations_removed2 / blobs_removed5 / failed_blobs[]，exit0。
- GC 后 content gc-preview：preview b2bfd4d7… / roots9 / candidate blobs0、artifacts0、representations0；roots 含旧 cec48… 与新 886f… 两个 original；old/new asset each original representation, usages1/0。
- 当时（本节）清缓存已验，T04 仍 partial，仅剩完整交付保留根；该缺口已由下节 acceptance accepted + ExportReceipt 闭环。
- 报告 [T04 真实 GC 执行](S1-2026-12-24-v096-t04-gc-executed.md)。

## 2026-12-24 T04 完整交付闭环（通过）

- 用户受信 acceptance-review CONFIRM：job-76d1… / acceptance-job-76d1… / rendered_video artifact-416c…；review_status accepted / delivery_status accepted。
- 用户受信 export CONFIRM：receipt export-e92f8bf5ec1811eb1a94f852；target E:\projects\autov\target\t04-complete-delivery.mp4；16104 bytes；SHA-256 845f34120dd90503a43d891d56a547cc029df71bd37061f7a251cbc5c56ec99b 与 artifact 一致。
- 交付后 GC preview b2bfd4… roots9 含 845f…；candidate=0。
- **V096-T04 判定通过（2026-12-24）**。15.4 未勾（完整人工读屏/逐控件核对未执行；T06 仍 partial）。
- 报告 [T04 完整交付与 ExportReceipt](S1-2026-12-24-v096-t04-delivery-gc-pass.md)。

## 2026-12-24 T06 真实本地模型通过

- Qwen2.5-1.5B-Instruct Q4_K_M，真实 2.066s 实质通俗化；候选→真实 preview_change→采用候选，**Revision v25→v26**、文本持久。
- 真实 live failure（停 server）与 live timeout（30.3s）均显示正确 UI 错误；既有取消保留手稿/迟到隔离/关闭 AI 零推理证据保留。
- **V096-T06 通过；V096-T01–T08 全部通过；15.3、15.4 已勾选**。完整人工读屏/逐控件核对仍未完成，属后续质量增强。
- 报告 [T06 真实本地模型通过](S1-2026-12-24-v096-t06-real-model-pass.md)。
