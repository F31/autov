# V096-T04 完整交付与 ExportReceipt（2026-12-24）

## 交付审阅

- 用户通过交互式 `autov-approve acceptance-review --job job-76d1f28c7eb6dc1d88423053 --actor local-user --decision accept` 并输入 CONFIRM
- AcceptanceReport 现为 `technical_status=passed` / `review_status=accepted` / `delivery_status=accepted`
- reviewer local-user；note: T04 complete delivery: accept rendered_video artifact-416c71862e89370f323f188c for delivery

## 正式交付

- 用户通过交互式 `autov-approve export --job job-76d1… --artifact artifact-416c… --target E:\projects\autov\target\t04-complete-delivery.mp4 --actor local-user` 并输入 CONFIRM
- ExportReceipt：`export-e92f8bf5ec1811eb1a94f852`
- 导出文件 `reports/evidence/2026-12-24-v096-t04-t07/t04-complete-delivery.mp4`
  - 16,104 bytes
  - SHA-256 `845f34120dd90503a43d891d56a547cc029df71bd37061f7a251cbc5c56ec99b`
  - 与 artifact-416c… / rendered_video 845f… 一致
- `autov exports job-76d1…` 返回该 receipt（acceptance_id, artifact_id, content_hash, byte_len, actor, exported_at_ms 均一致）

## 交付后 GC preview

- preview_hash `b2bfd4d77dd14c8ba82e4ac296841903678a6859b65d1760e762d884e2a61317`
- root_hashes 9，含已交付视频 845f…；candidate blobs/artifacts=0
- （上一步实际 GC 已将 candidates 清为0；交付后只做 preview，未再执行第二次 GC，因为已无候选）
- delivery accepted + receipt 存在后，原 rendered_video artifact 仍为保留根，且导出文件可独立读回
- content retention 列表为空（自动 roots / delivery root 由用例管理）

## 结论

- V096-T04 的“完整交付保留根”已闭环：acceptance accepted + export receipt + 导出文件 hash一致 + GC preview根完整
- **V096-T04 判定通过（2026-12-24）**；15.4 仍保留未勾（完整人工读屏/逐控件人工核对未执行，且 V096-T06 仍 partial）
- 证据：t04-delivery-acceptance-after.json、t04-complete-delivery-exports.json、t04-after-delivery-gc-preview.json、t04-complete-delivery.mp4