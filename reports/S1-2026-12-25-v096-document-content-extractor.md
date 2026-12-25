# 4.3 文档内容提取 provider 切片（2026-12-25，partial）

- 依据 content-only scope ADR，Base 只做正文/大纲/备注/来源定位；无页面视觉、无 PDFium/LibreOffice。
- 依赖 ADR：zip 2.2.2(default-features=false, deflate, MIT)、quick-xml 0.42.0(MIT)、lopdf 0.48.0(MIT) 加入 workspace/providers；精确锁定；不进入 Core/Compiler。
- 新增 `providers/autov-providers/src/document_content.rs`:
  - `extract_document_content(source_kind, source_asset, bytes)` → `DocumentContentReport`
  - PDF：lopdf load_mem；is_encrypted 拒绝；页树/页数上限；逐页 `extract_text_with_limit`；按行/段落定位；空文本/提取失败 → MissingText content loss；无 OCR。
  - PPTX：有界 ZIP 解包；presentation relationship 决定 slide 顺序；标题占位符与正文段落 level→outline；paragraph text blocks；notesSlide text；ExternalLink / audio-video / OLE relationship loss；空 slide MissingText；不渲染页面。
  - 安全：source 64MiB、zip entries 2048、XML 4MiB、pages256、paragraph/slide 512、PDF text 8MiB；无网络、无宏/OLE执行；路径规范化防 zip-slip 到包外引用。
- `DocumentContentLossKind` 增加 ExternalLink。
- 测试 document_content 3 passed：PPTX 乱序 relationship 仍按 presentation order、标题/多级 outline、notes、external/media/OLE/MissingText loss；PDF lopdf 生成的文本页成功抽取、source_asset/parser 保持；坏输入拒绝。
- full workspace Rust passed=425 failed=0 ignored=2；architecture dependency/constraint gates passed。

**未完成**：尚未把 document content extractor 接入 LocalImportProvider/ImportSession/ImportReport；尚无真实 G03 样例；4.3 不勾。