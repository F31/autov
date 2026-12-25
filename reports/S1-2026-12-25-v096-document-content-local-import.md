# 4.3 文档内容导入 LocalImport 接入（2026-12-25，partial）

- LocalFileImportProvider 在媒体 sniff 前：
  - `%PDF-` 或 ZIP PK magic → 读取有界完整文件（≤64MiB），`detect_document_content_kind`：word/document.xml→DOCX，ppt/presentation.xml→PPTX，否则回落原 sniff。
  - 调用统一 `extract_document_content(kind, bytes)`，返回 LocalImportResult：SourceAsset、kind media_type、format_report.detected_format、document_content_report=Some，无 derivatives。
  - 取消检查生效；读取/I/O/解析错误 structured stage local.import。
- `DocumentContentReport` 移除 source_asset（资产身份由外层 ImportReport 持有），adapter port 改为 `extract(bytes)`，避免 fake AssetId。
- `DocumentContentKind` 增加 media_type/format_name; ImportValidator recursively `document.validate()` when embedded.
- 测试：`local_import_provider_returns_document_content_reports` 覆盖 PDF/PPTX/DOCX 经 LocalFileImportProvider 返回 content report、无 derivatives。document_content 6 tests.
- full workspace Rust passed=428 failed=0 ignored=2。

**未完成**：真实 G03 文档内容样例集可复现性尚未补；4.3 不勾。