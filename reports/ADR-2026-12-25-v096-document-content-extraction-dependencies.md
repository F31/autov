# ADR: 文档内容提取的最小第三方依赖

- 状态：Accepted（仅用于 Base 文档内容来源，不用于页面渲染）
- 日期：2026-12-25
- 关联：4.3、`ADR-2026-12-25-v096-document-content-only-scope.md`

## 背景

Base 已确定不从 PDF/PPTX 保留原页面视觉，只提取正文、大纲/标题、备注与来源
定位。该路径仍需要读取 ZIP/OOXML 和 PDF 文本对象，但不引入 PDFium、
LibreOffice、Office COM 或任何页面 Renderer。依赖必须满足有界、只读、
可测试、许可清晰，避免为页面渲染引入大型运行时。

## 决策

仅向 `autov-providers` 增加三个 MIT 许可依赖：

- `zip = 2.2.2`，关闭默认特性，仅启用 `deflate`：读取有界 PPTX 包。
- `quick-xml = 0.42.0`：流式读取 `presentation.xml`、relationship 和 slide
  XML 的受限子集。
- `lopdf = 0.48.0`：读取 PDF 页树，并用 `extract_text_with_limit` 做有界文本
  提取；不用于渲染页面，也不写回 PDF。

上述版本均为精确锁定，直接依赖许可均为 MIT（从本地 crate 元数据核对）；实际
发布仍需把传递依赖纳入 SBOM，并在升级时重新做许可/CVE 审核。当前 rustc 1.100.1
满足其 rust-version。

## 边界

- PPTX：只读取 ZIP/OPC/OOXML 子集：slide order、标题/正文段落、
  paragraph level、notes、外部链接/媒体关系作为内容损失；不生成页图、不执行宏/
  OLE/ActiveX、不访问外部 relationship。
- PDF：只读页树与文本；加密 PDF 直接拒绝；单页提取按大小上限执行；无文本或
  提取失败记录 `MissingText`，扫描 PDF 的 OCR 不在本轮范围。
- 任何输入都须限制源字节、ZIP entry 数、XML/文本大小、页数和段落数；解析错误
  返回结构化的内容导入错误，不把失败伪装成空成功。
- 不引入 PDFium、LibreOffice、PowerPoint COM 或任何页面 Renderer；这些仅可作为
  Base 外的可选视觉导入包，后续单独 ADR。
- 这些依赖不得进入 Core/Compiler 的纯领域 API；解析仅位于 Provider 适配层，
  Core 只接收已校验的 `DocumentContentReport`。

## 验证

- 用合成 PPTX（含乱序 slide relationship、标题、多级正文、notes、外链/媒体
  relationship）和 PDF（由 lopdf 生成含文本的页面）做真实提取测试。
- 测试验证文本/大纲/备注/页码段落定位、slide order 以 presentation
  relationship 为准、缺失文本 loss、损坏输入拒绝；抽取结果可复现并满足
  `DocumentContentReport::validate`。
- 不验证页面视觉、字体保真、动画还原或原页面 Blob；这些不在 Base 范围。
