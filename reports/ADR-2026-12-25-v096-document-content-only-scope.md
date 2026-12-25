# ADR: Base 文档导入仅做内容来源，不做 PDF/PPTX 页面视觉渲染

- 状态：Accepted（产品范围决定，2026-12-25）
- 关联：4.3、5.8、`ADR-2026-12-25-v096-document-import-dual-chain.md`

## 背景

PDF/PPTX 页面视觉保真导入需要页面排版引擎、字体/动画/复杂对象还原与
Renderer 证据；它属于“保留原文档视觉”的产品能力，不是视频编辑/生成主链的
必要条件。Base 的目标是让 Prompt、脚本、模板与文档内容进入 native Scene /
Composition，再经 Compiler、2D Renderer 与 FFmpeg 成片。产品负责人已确认 Base
不要求导入 PDF/PPTX 后原样保留其视觉页面。

## 决策

### 4.3：文档只作为内容来源

- PDF/PPTX 只提取正文、标题/大纲层级、备注、页码/段落来源定位，以及明确记录
  未能提取的内容。
- MUST NOT 生成原页面视觉、逐页 visual_only/editable/mixed 标记或页面图像。
- MUST NOT 为 4.3 默认引入 PDFium、LibreOffice、Microsoft Office COM 或其它
  PDF/PPTX 页面渲染器；也不把文档原版式、字体、动画、图表/复杂对象和媒体
  冒充为原生可编辑对象。
- 内容导入仍须安全处理：有界解压/解析、禁止宏/ActiveX/嵌入脚本执行、禁止
  网络/外部关系访问、限制页数/对象数/大小，损坏或加密文档按安全策略拒绝或
  降级，并报告内容损失。
- 未提取的版式/字体/动画/图表/复杂对象/媒体必须作为内容损失报告，不能因
  标题与正文提取成功就宣称原文档完整支持。
- 文本/大纲/备注提取后可进入原生场景生成提案（例如 template/slot 或
  CompositionCommand）；提案必须经既有采用/CAS 才成为 Revision，不能自动
  生成项目事实或生产 Job。

### 5.8：原生画面视觉覆盖编辑

- 覆盖编辑不依赖文档页面模型或原页面 Blob。
- 覆盖层作用于原生 Scene/Layer、图片或视频帧 Representation，支持裁剪/遮罩、
  文字/图片、区域放大、高亮与撤销。
- 覆盖层通过 Composition 命令提交新 Revision；原底层场景、图片或视频
  Representation 的 content hash 不变。
- 界面/报告仍须标明“覆盖编辑非源对象恢复”；不承诺从原文档对象无损恢复。

### 旧视觉页面方案的处理

- 删除 Base 的 `DocumentImportReport` 页面视觉合同、页面模式、对象可编辑性、
  残页背景与 related tests；`ImportFormatReport.document_report` 字段也删除。
- 旧 ADR `ADR-2026-12-25-v096-document-import-dual-chain` 标为 Superseded；
  仅作为未来可选“文档视觉导入包”的参考，不进入 Base。
- 已追加的文档视觉导入任务/证据不再作为 4.3 验收依赖；4.3 新验收为文档内容
  样例集可复现、正文/大纲/备注/来源定位齐全。

## 依赖

- 本轮不新增第三方依赖，也不引入 PDF/PPTX Renderer。
- 内容提取所需的 ZIP/XML/PDF 文本解析器仍需后续 ADR/许可/安全评审后确定；
  应优先轻量、确定性、可测试，不因页面视觉渲染需要而引入大型运行时。
- Prompt→video 或 AI 生成能力作为可选 Provider，生成 clip 被视为普通素材；
  不作为 Base 原生编辑器的替代事实来源，也不引入 PDF/PPTX 页面渲染依赖。

## 后果与验证

- Base 保持轻量：编辑主链继续为 native Scene/Composition → Compiler →
  2D Renderer → FFmpeg，不依赖文档 Renderer。
- 4.3 G03 文档内容样例必须验证正文/大纲/备注、来源定位、内容损失和安全拒绝；
  不得出现页面 Blob/visual mode 验收项。
- 5.8 验证覆盖层不修改底层素材、拖动/撤销/重开、报告明确覆盖编辑非源对象恢复。
- 若未来确实需要保留文档原版式，可另立可选包与批准的页面导入 ADR，但不得
  反向成为 Base 的视频编辑依赖。
