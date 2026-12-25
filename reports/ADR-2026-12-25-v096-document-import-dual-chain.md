# ADR: 文档导入的单一页面权威、双链与对象级可编辑声明

- 状态：Superseded（仅保留为将来可选文档视觉导入包的参考；不进入 Base 4.3/5.8）
- 日期：2026-12-25
- 关联：4.3、5.8、S1-2026-12-25-v096-document-import-contract.md

> 2026-12-25 产品范围决定：Base 不要求保留 PDF/PPTX 原始页面视觉。
> Base 只把 PDF/PPTX 作为内容来源，提取文字/大纲/备注后生成原生视频场景。
> 本 ADR 的 PDFium + LibreOffice + 页面残页混编方案延期为 Base 外的可选文档视觉导入包。
> 当前范围见 `ADR-2026-12-25-v096-document-content-only-scope.md`。

## 背景

4.3 需要真实 PDF/PPTX 页面导入。结构、视觉、文本与可编辑对象是不同能力，
不能用单个 `full_support` 布尔代替。PPTX 转成 PDF 只能得到静态视觉结果，
不能从 PDF 反推原始对象语义。Mixed 编辑若直接用完整页图加原生对象覆盖，
会把原文字留在背景里形成重影。

## 决策

### 1. 单一页面光栅化权威

- PDF 页数、页尺寸、旋转/CropBox、文本 span、链接与页面视觉结果以固定版本的
  PDFium Worker 为正式权威。
- PDFium 放入独立受限 Worker，不能进入 Core Host。构建时明确关闭
  JavaScript/XFA（如 `pdf_enable_v8=false`、`pdf_enable_xfa=false`）。
- `lopdf` 不是默认依赖。只有出现 PDFium 不覆盖的对象级诊断/交叉验证需求时，
  才增加为辅助读取器；两者出现差异时记录 ParserDiscrepancy，生产结果仍以当前
  锁定 Provider 为准，不能让两个解析器轮流充当权威。

### 2. PPTX 双链

- 视觉链：原始 PPTX → LibreOffice Impress Worker，固定输出过滤器
  `impress_pdf_Export` → 派生 PDF Artifact → PDFium Worker → 页面
  Representation。
- 结构/语义链：原始 PPTX → Rust 有界 OPC/OOXML 子集读取 → slide order、
  layout/master/theme、notes、media、relationship、shape source map。
- 可编辑对象转换只从原始 OOXML 白名单对象映射到 CompositionCommand[]；
  不能从 LibreOffice 产出的 PDF 推测对象。
- 原始 PPTX 作为 SourceAsset 保持不变；派生 PDF 与页面图片是派生
  Representation/Artifact，不是新的创作事实。

### 3. 能力分级

报告不再使用 `full_support` 布尔，改用：

- `structure: Full | Partial | Failed`
- `visual: Available | Degraded | Unavailable`
- `text: Full | Partial | Unavailable`
- `semantics: Full | Subset | None`
- `animation: Full | Subset | Ignored | Unsupported`
- `notes: Full | Partial | None`

页面模式：

- `VisualOnly`：完整页图 + 用户新增覆盖，不声称编辑原对象。
- `Mixed`：残页背景（移除已转换对象）+ 原生对象；原文字不能还在背景中。
- `EditableSubset`：页面仅部分对象原生可编辑，其余保留视觉或标为损失。
- `Unsupported`：没有可用视觉或语义，不生成页面可用性声明。

### 4. 来源、Representation 与字节往返边界

- 每个可编辑对象必须带 `DocumentObjectSourceRef`
  （package_part、shape_id、name，可选 paragraph/run 范围）与对象级 loss。
- `DocumentPageRecord.source_content_hash` 是源内容 hash；
  `representations` 是经 Renderer 生成的缩略图/Proxy/全分辨率页图。
  源码 hash 不能冒充渲染页 Blob。
- 不承诺 PPTX → Composition IR → PPTX 字节级无损往返。只要求原文件保留、
  稳定来源定位、语义保真、视觉对照和损失可见；只有独立导出能力才验证往返。

### 5. Mixed 残页

- 首版先交付 VisualOnly + 新增覆盖。
- 真正的 Mixed 必须先由原始 OOXML 选择可安全转换对象，生成“移除这些对象的
  派生残页 PPTX”，再经 LibreOffice→PDF→PDFium 生成残页背景，原生对象按
  source map 对齐。
- 不支持的 SmartArt、复杂图表、OLE 等保留在残页背景并标 `VisualOnly` 或 loss。
- 残页生成/渲染失败时该页退回 VisualOnly 并记录原因，不能宣称 Mixed 成功。
- 残页是派生临时 Artifact，不修改原 PPTX，也不成为第二项目事实。

### 6. 依赖与证据门禁

- 本轮曾临时试验 `zip`、`quick-xml`、`lopdf`，未提交并已撤销。
- 在 ADR/许可评审批准前不引入第三方依赖。后续必须记录：直接/传递依赖树、
  许可证/SBOM、CVE 与维护状态、unsafe/FFI 范围、实际安装包/二进制/RSS/启动
  成本、自己补语义的成本，不能仅用 lockfile 行数判断。
- LibreOffice Worker 固定 build/hash、用户 Profile、输出过滤器及选项、字体环境、
  超时/资源限制、私有 staging；不复用用户 GUI 会话；同一 Profile 不并发。
- 字体环境进入渲染证据与缓存键：source hash、parser version、
  renderer build hash、export filter/options hash、font environment hash、
  page index、crop/rotation、target size、pixel format、color profile。
- 导入时只生成结构/损失报告与低清缩略图；进入故事板按需 Proxy，正式编辑/
  导出才生成目标分辨率页 Representation。

## 首版边界

- 先完成 VisualOnly + notes/text 语义草稿，不要求完整 PPTX 可编辑还原。
- 白名单对象首批：普通文本框/标题正文占位符、有限段落/run 样式、基础矩形/
  圆角矩形/直线、普通图片及裁剪；组合整组支持或整组视觉化。
- 表格、图表、SmartArt、公式、OLE、嵌入工作簿默认视觉保留或不支持，绝不执行。
- 动画/切换/触发器记录损失；音视频作为媒体/海报帧关系导入，不指望 PDF 保留动态。

## 后果与验证

- G03 fixture 必须覆盖旋转/CropBox、中文 CID 字体、缺字、透明度、扫描 PDF、
  加密、JS/Launch/外链、损坏页树、超大页面；PPTX 覆盖 slide 顺序、master/
  layout/theme 继承、Strict/Transitional、AlternateContent、组合/z-order/旋转、
  中文换行/溢出、图表/SmartArt/OLE/媒体、备注关系、隐藏页、外链、ZIP 重复/
  路径穿越/压缩炸弹/XML 实体与深结构。
- Mixed 专项必须自动检查：被转换对象已从残页移除、原生对象对齐、改文字旧文
  不残留、删除对象无背景副本、不支持对象仍保持视觉、失败不误标 Mixed。
- 所有报告以 source hash、parser version、renderer build hash、export options、
  font environment、page index 与 representation 参数作为缓存/证据身份。
