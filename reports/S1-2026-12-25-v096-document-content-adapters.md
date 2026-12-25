# 4.3 统一文档内容适配接口与 DOCX 支持（2026-12-25，partial）

- `DocumentContentAdapter` port（contracts）：kind/parser/extract(source_asset,bytes)→DocumentContentReport；实现方仅 Provider 层。
- `DocumentContentExtractor` 组件：默认注册 PdfDocumentContentAdapter / PptxDocumentContentAdapter / DocxDocumentContentAdapter；按 kind 调度、校验 report parser/validate；`extract_detected` 通过 PDF magic 或 ZIP part (`word/document.xml` vs `ppt/presentation.xml`) 识别。
- DocumentContentKind 增加 Docx。
- DOCX adapter：有界 ZIP 读取 `word/document.xml`；解析 w:p 文本、w:pStyle (Title/HeadingN)、w:outlineLvl、正文段落定位；comments/footnotes/endnotes 不提取并记 UnsupportedObject 损失；空正文 MissingText。仍不做页面布局/渲染。
- 测试 document_content 5 passed：原有 PDF/PPTX/Malformed，新增 DOCX title/heading/body/comments loss 与 unified detect+dispatch，空 adapter 返回 UnsupportedCapability。
- full workspace Rust passed=427 failed=0 ignored=2；architecture dependency check passed。

**未完成**：LocalImportProvider/ImportSession/ImportReport 尚未调用 DocumentContentExtractor；尚无 G03 真实样例。4.3 不勾。