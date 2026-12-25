# 4.3 文档内容来源导入 closure（2026-12-25）

## 结论

4.3 已按“仅内容来源、不做原页面视觉”范围闭环。PDF/PPTX/DOCX 经统一
`DocumentContentAdapter`/`DocumentContentExtractor` 提取正文、标题/大纲、备注与
来源定位，接入 LocalImportProvider 与 ImportReport，并具备安全边界、loss 报告、
G03 固定 fixture 指纹和真实业务样本探针。

## 实现

- `DocumentContentReport` schema v1：title/outline/text_blocks/notes/losses；
  不含页面视觉、页面模式、页面 Blob 或对象编辑性字段。
- `DocumentContentAdapter` port（contracts）：
  - PDF adapter：lopdf 页树 / 逐页 bounded text / page+paragraph locator / MissingText；
  - PPTX adapter：slide relationship 顺序 / 标题/段落 level→outline / notes /
    external/media/OLE relationship loss；
  - DOCX adapter：word/document.xml / Title / HeadingN/outlineLvl / 正文段落 /
    comments/footnotes loss。
- `DocumentContentExtractor`：统一注册、按 kind 调度、parser 一致性检查、report validate、
  PDF magic / ZIP part 类型探测、`extract_detected`。
- `LocalFileImportProvider`：媒体 sniff 前识别文档，读取有界文件，产出 SourceAsset +
  `ImportFormatReport.document_content_report`；不生成视觉页、Proxy/Thumbnail。
- `ImportReport::validate` 递归校验嵌入的 document content report。
- `DocumentContentKind` 有 PDF/PPTX/DOCX、media_type、format_name。

## 安全边界

- 源文件 64 MiB；PDF/PPTX 256 页/张；ZIP entries 2048；XML entry 4 MiB；PDF
  文本 8 MiB/页；PPTX 段落 512/slide。
- encrypted PDF 拒绝；malformed/truncated PDF/PPTX 拒绝；oversized source 在解析前拒绝；
  PDF 空页树/页数超限有明确诊断。
- ZIP relationship target 归一化、越界拒绝；不访问外链、不执行宏/OLE/ActiveX。
- 没有 PDFium、LibreOffice、Office COM、页面 Renderer 或视觉页 Blob。
- 解析依赖仅为 zip 2.2.2、quick-xml 0.42.0、lopdf 0.48.0（MIT，Provider 层），
  已记录 ADR 与 SBOM 后续要求。

## 验证

- `document_content` tests：**10 passed**
  - PDF/PPTX/DOCX 正常提取；
  - presentation relationship 乱序仍按正确 slide 顺序；
  - 标题/多级 outline/正文/notes/loss；
  - 加密 PDF、超 256 页、超过 64MiB 均拒绝；
  - 损坏/截断/not-PDF 输入拒绝；
  - LocalImportProvider 对三类文档返回 content report；
  - 统一 extractor detect/dispatch；
  - G03 固定 fixture canonical hash：
    - PDF `6edbe1463e11824f4a5b383c214bc59772b96875046f997383acc14be70d745a`
    - DOCX `2b67c78850947f072de6647545255985f1e03b8b73fffb80109f35f6c84bc0e0`
    - PPTX `fe1bfb5cf4953084c9ddf578fd6be679efe65110269087c0e755bf1a0a5d1bd3`
- 真实样本探针（3 个业务目录）：178 个真实文档中 174 成功；2 PDF 页数超限
  （6866/1321>256），1 PDF/1 PPTX 超 64MiB；4 个 `~$` Office 锁文件忽略；
  无 panic。详见 `S1-2026-12-25-v096-document-content-sample-probe.md`。
- 受控放宽到 128MiB/8192：4 个超限样本 4/4 成功，但 6866 页 PDF debug 约 236s、
  299,896 text block，因此默认保留 64MiB/256；后续大文档需分页/分段设计。
- 全 workspace 回归通过（见提交日志对应测试数）。

## 明确边界

- 不保留 PDF/PPTX 原页面视觉，不生成页图，不做 visual_only/editable/mixed。
- 无可靠 OCR：扫描/空文本 PDF 记 MissingText。
- PDF 无大纲/notes；DOCX comments/footnotes/endnotes 未抽取并记 loss；PPTX 标题
  占位符稀疏，正文/大纲仍提取。
- 超大文档按当前资源边界安全拒绝，不隐式截断或冒充完整。

## 关联

- `ADR-2026-12-25-v096-document-content-only-scope.md`
- `ADR-2026-12-25-v096-document-content-extraction-dependencies.md`
- `S1-2026-12-25-v096-document-content-sample-probe.md`
