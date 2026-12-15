# G03 文档导入初始切片报告：合成样例、损失与安全拒绝

- 实验：G03 — 文档导入保真、损失报告与安全
- 状态：in_progress（本切片已完成；G03 整体与任务 `1.4` 未通过、未勾选）
- 对应任务：`build-base-v092#1.4`
- 计划：`experiments/plans/G03.md`
- 实验区：`experiments/g03_docs/`
- 日期：2026-12-15（UTC+08:00）
- 范围声明：本报告只覆盖**隔离分析切片**。没有实现生产 ImportAdapter / DocumentIR / ImportReport，没有创建 Project、Revision、Analysis 或 Job，也没有把分析候选标签当作正式导入完成证据。

## 1. 目标与假设

验证在不依赖授权外部文档的前提下：

1. 能否用合成样例覆盖 G03 预登记的 PPTX/PDF 样本类别（文本、复杂图形、备注/音频、动画、缺字体、外链、扫描页、损坏、宏、加密等）；
2. 一个隔离分析 Harness 能否安全识别类型、提取文本/元数据、给出逐页状态与损失候选、报告安全标记并拒绝恶意输入；
3. 当前本机工具能否真实渲染页面，以及在缺少可靠/可分发页面渲染器时能否诚实保持“不得宣称完整 PPTX 支持”的边界。

限制：所有样本均为自合成，不代表真实世界文档的完整复杂度；逐页 `editable/mixed/visual_only` 是分析规则给出的**候选标签**，不是已实现导入产品的真实标签。

## 2. 环境与版本

- Windows 11 64 位；Python 3.14.3；隔离虚拟环境 `experiments/g03_docs/.venv/`（已 gitignore，不提交）。
- 实验依赖（`experiments/g03_docs/requirements.txt`，从公开 PyPI 安装到隔离环境，未安装到系统 Python）：
  - `python-pptx 1.0.2`（MIT）、`pypdf 6.1.1`（BSD-3-Clause）、`reportlab 4.4.4`（BSD）、`pypdfium2 5.0.0`（BSD-3-Clause / Apache-2.0 / 随附 PDFium BSD-3-Clause）、`Pillow 13.0.0`（MIT-CMU）、`lxml 6.2.1`（BSD-3-Clause）、`XlsxWriter 3.3.6`（BSD-2-Clause）、`charset-normalizer 3.5.3`（MIT）、`typing_extensions 4.16.0`（PSF-2.0）。
- 页面渲染工具探测（`outputs/render-probe.json` 的 `tool_probe`）：
  - **LibreOffice/soffice：不存在**；`pdftoppm`、`mutool`、`gs` 均不存在。
  - **Microsoft PowerPoint 16.0 COM：本机存在**（`C:\Program Files\Microsoft Office\root\Office16\POWERPNT.EXE`，COM ProgID 已注册）。仅用于白名单样本的本地参考基线，`AutomationSecurity=3` 禁用宏、只读/无窗口打开。
  - **PDFium via pypdfium2 5.0.0：可用**，用于 PDF 页面栅格化；不执行 PDF JavaScript、不跟随链接。
  - WPS Office 本机存在，但本实验未探测、未使用。
- 无付费服务、无网络下载外部文档/字体/模型；未使用第三方专有字体文件。

## 3. 输入与 Fixture

所有样本由 `experiments/g03_docs/scripts/generate_fixtures.py` 生成，来源为自合成（self-authored synthetic），许可为项目自有测试数据（project-owned synthetic test data）；不含第三方样例、图片、音频或字体文件。`fixtures/manifest.json` 记录每个文件的字节数、SHA-256、来源、许可、预期结论和实验局部限制。

| Fixture ID | 文件 | 字节 | SHA-256 | 决策 |
|---|---|---|---|---|
| pptx-content | `pptx_content.pptx` | 64413 | `6c6cd90b3d7e308dd9d061fb97e0976d6089754179680b282d110b88e77649a9` | accepted |
| pptx-missing-font | `pptx_missing_font.pptx` | 33408 | `9775f0d10bdfa7dd642115fa447fb71a9acb31ef6606d88c9408df803595eeda` | accepted_with_warnings |
| pptx-external-link | `pptx_external_link.pptx` | 33745 | `08f3e4fa536ebcbda8174d72e5f6a43f4eeeefe5265795c59f8fcd61baef5f87` | accepted_with_warnings |
| pptx-embedded-ole | `pptx_embedded_ole.pptx` | 44927 | `733015242b0113947192b65e0d44624fcff92f767f5c950fcf06ba8bed1ff771` | rejected |
| pptm-macro-indicator | `pptm_macro_indicator.pptm` | 29257 | `4835524b1e62642bf37866f22ef3b70e4159f0b0abbbc83466d10b9240dbaaf5` | rejected |
| pptx-corrupt | `pptx_corrupt.pptx` | 512 | `7bcf47115c2c7c071208ec0903d7f9f823100aea6991d3f226674900c7797986` | rejected |
| pptx-zip-bomb | `pptx_zip_bomb.pptx` | 65779 | `bb33ccbf6fabc9c4d62340411059ed29a211af6e949de153bb167569edf38e0d` | rejected |
| pptx-path-traversal | `pptx_path_traversal.pptx` | 978 | `4df2928a7565393ac27cb7160e403133ecadf77241c19248866b9edaef38c73b` | rejected |
| pptx-malicious-xml | `pptx_malicious_xml.pptx` | 28672 | `5ad21b3ecd033ddf2c1a8612c105d1d2f7ace582e621d918149360e53deb524d` | rejected |
| pdf-text | `pdf_text.pdf` | 3065 | `5cc3292d6b41114de8482698431ce6f0abeb72a7a9006b62bc65c5c7ba35156e` | accepted |
| pdf-scanned-image | `pdf_scanned_image.pdf` | 718781 | `8165509dcd1bf536d049b29757046aeb7c27fe5c1a71f255191478ab93d4b83d` | accepted_with_warnings |
| pdf-missing-font | `pdf_missing_font.pdf` | 885 | `8d2f93f108adeb71fc96fb0700c5f932ba7f833bd5be2b0099db55b729419a49` | accepted_with_warnings |
| pdf-external-links | `pdf_external_links.pdf` | 2359 | `9180b4042d8b777b6647a57b7944a9ed264ffc6b9f4bc2ee8ca7cb10acf60f20` | accepted_with_warnings |
| pdf-encrypted | `pdf_encrypted.pdf` | 2385 | `81689f4cddb5a72b425f54868bf4e668d6c80059559b6fd0735147c1f5734d6b` | rejected |
| pdf-corrupt | `pdf_corrupt.pdf` | 338 | `49bc551393eefd503d8094544c07a289649bb750696dd6b9b10f1432520c1d18` | rejected |
| pdf-over-limit | `pdf_over_limit_pages.pdf` | 62612 | `1146f288a0ab407f1aeacb727aea90abde90d915e80aa83ad02e5f5d622f7a86` | rejected |

补充说明：

- `pptx_content.pptx` 含 3 页：第 1 页文本/中文文本/形状/表格/图片/原生图表/内嵌 WAV/备注/淡化转场；第 2 页含 1 个点击触发的 Appear 动画（DrawingML timing，`presetClass="entr"`）；第 3 页标记隐藏（`show="0"`）。
- `pptm_macro_indicator.pptm` 的 `ppt/vbaProject.bin` 是占位字节，不是有效 OLE 复合文件，也不含可运行 VBA；它只用于测试宏标记检测，从未被 Office 打开。
- 外部链接目标全部使用保留域 `.invalid`，并带合成查询串，用于测试脱敏与“不抓取”行为。
- 加密 PDF 使用非空用户/所有者口令，但 Harness 不尝试解密。
- 实验局部限制（不是产品合同值）：ZIP 最多 256 项、解压总量 32 MiB、压缩比上限 100x（仅对 ≥1 MiB 成员）、最多 200 页 PPTX、最多 100 页 PDF、单 XML 部件最多 16 MiB。

## 4. 预登记门槛与结果

| 门槛 | 预登记要求（G03 计划） | 实际结果 | 判定 |
|---|---|---|---|
| 保真/可编辑 | 简单结构尽量保留；复杂对象允许扁平化但必须报告；不得把视觉页标成完整可编辑 | 分析层能识别文本/形状/表格/图片并报告图表、媒体、动画、转场等损失候选；未实现可编辑重建 | 部分（分析层通过；产品导入未验证） |
| 逐页状态 | 每页有 visual_only/editable/mixed 标签，缺失字体、动画降级、外链、备注和音频记录 | 3 页 PPTX 得到 mixed/mixed/editable 候选；PDF 页为 visual_only；备注/音频/动画/转场/字体/外链均记录 | 部分（候选标签，非正式 ImportReport） |
| 损失报告 | 所有丢失/降级/不支持项可定位到文件/页/对象；与实际导入产物一致 | 损失项含页码、对象、部件、处置方式和原因；无正式导入产物可做一致性核对 | 部分 |
| 安全 | 宏/嵌入程序不执行；路径穿越、ZIP 炸弹、恶意 XML、超限输入被拒绝或安全隔离；原件不修改 | 9 个安全/坏样本全部拒绝；无解包落盘、无网络、无宏/OLE 执行；渲染前后 PPTX 哈希一致 | 测试样本通过 |
| 支持边界 | 没有可靠页面渲染器时不得声明完整 PPTX 支持；PDF 不承诺任意页面完全可编辑 | 无可靠/可分发无头 PPTX 渲染器；本地 PowerPoint COM 仅作参考；报告显式声明 `full_pptx_support_claimed=false` | 通过（边界诚实） |
| 视觉/版本 | 原页面基准（可得时）用于对比；缺失字体/素材有可操作提示 | PDFium 渲染 4 个 PDF 样本；PowerPoint 参考渲染 2 个白名单 PPTX 样本；无像素 diff oracle；缺字体有报告 | 部分 |
| 采用 | 导入不自动创建项目/Revision/Analysis/Job；后续采用走正常命令 | 分析 Harness 不创建任何正式状态对象，只写实验文件 | 通过（不适用） |

结论：本切片满足“安全拒绝与诚实支持边界”的已验证部分；**G03 整体和任务 1.4 仍未完成**。

## 5. 执行命令与实际轨迹

实际命令均在仓库内实验区执行；日志在 `experiments/g03_docs/outputs/`。

```text
# 环境（一次性）
python -m venv experiments/g03_docs/.venv
experiments/g03_docs/.venv/Scripts/python.exe -m pip install -r experiments/g03_docs/requirements.txt
-> 依赖安装成功（隔离环境）

# 生成样本
experiments/g03_docs/.venv/Scripts/python.exe experiments/g03_docs/scripts/generate_fixtures.py
-> Generated 16 fixtures in E:\projects\autov\experiments\g03_docs\fixtures
-> exit 0

# 分析
experiments/g03_docs/.venv/Scripts/python.exe experiments/g03_docs/scripts/analyze.py `
  --fixtures-dir experiments/g03_docs/fixtures --out experiments/g03_docs/outputs/analysis.json
-> fixtures=16 accepted=7 rejected=9
-> exit 0

# 渲染探测
experiments/g03_docs/.venv/Scripts/python.exe experiments/g03_docs/scripts/render_probe.py `
  --fixtures-dir experiments/g03_docs/fixtures `
  --analysis experiments/g03_docs/outputs/analysis.json `
  --out experiments/g03_docs/outputs/render-probe.json
-> pptx-content: status=rendered pages=3
-> pptx-missing-font: status=rendered pages=1
-> 4 个 PDF 样本渲染成功；10 个样本 not_rendered（拒绝或策略禁止）
-> exit 0

# 合并渲染结果到分析 JSON
experiments/g03_docs/.venv/Scripts/python.exe experiments/g03_docs/scripts/analyze.py `
  --fixtures-dir experiments/g03_docs/fixtures --out experiments/g03_docs/outputs/analysis.json `
  --render-probe experiments/g03_docs/outputs/render-probe.json
-> exit 0

# 自动化测试
experiments/g03_docs/.venv/Scripts/python.exe -m unittest discover -s experiments/g03_docs/tests -v
-> Ran 21 tests in 1.831s
-> OK
-> exit 0

# 语法检查
experiments/g03_docs/.venv/Scripts/python.exe -m compileall -q experiments/g03_docs/scripts experiments/g03_docs/tests
-> exit 0

# 隔离边界检查
node experiments/tools/check-boundary.mjs
-> Production manifests checked: 0
-> Experiment isolation check passed.
-> exit 0
```

分析结果摘要：

```text
pptx-content: decision=accepted pages={'mixed': 2, 'editable': 1} issues=-
pptx-missing-font: decision=accepted_with_warnings pages={'editable': 1} issues=missing_font
pptx-external-link: decision=accepted_with_warnings pages={'mixed': 1} issues=external_links
pptx-embedded-ole: decision=rejected pages=- issues=embedded_ole
pptm-macro-indicator: decision=rejected pages=- issues=macro
pptx-corrupt: decision=rejected pages=- issues=corrupt
pptx-zip-bomb: decision=rejected pages=- issues=zip_bomb
pptx-path-traversal: decision=rejected pages=- issues=path_traversal
pptx-malicious-xml: decision=rejected pages=- issues=xml_dtd_entity
pdf-text: decision=accepted pages={'visual_only': 2} issues=-
pdf-scanned-image: decision=accepted_with_warnings pages={'visual_only': 1} issues=no_text_layer,ocr_required
pdf-missing-font: decision=accepted_with_warnings pages={'visual_only': 1} issues=missing_font
pdf-external-links: decision=accepted_with_warnings pages={'visual_only': 1} issues=external_links
pdf-encrypted: decision=rejected pages=- issues=encrypted
pdf-corrupt: decision=rejected pages=- issues=corrupt
pdf-over-limit: decision=rejected pages=- issues=over_limit_pages
fixtures=16 accepted=7 rejected=9
```

## 6. 结果与证据

### 6.1 PPTX 内容样本（`pptx_content.pptx`）

- 第 1 页 `mixed`：形状/表格/图片/图表/音频形状/备注/Media timing/Fade 转场被识别；图表进入“扁平化为视觉对象”候选；音频只记录存在，未解码/未验证进入 DocumentIR；转场映射未验证。损失项定位到页 1。
- 第 2 页 `mixed`：检测到 1 个 `presetClass="entr"` 动画效果节点和备注；到受控 AnimationSpec 的映射未验证。
- 第 3 页 `editable`、`hidden=true`：`show=0` 被识别；隐藏页被记录，不代表其会被导入或显示。
- 媒体：`ppt/media/media1.wav`（`audio/x-wav`）、`ppt/media/image1.png`。
- 嵌入部件：`ppt/embeddings/Microsoft_Excel_Sheet1.xlsx` 被识别为图表数据工作簿（embedded spreadsheet package），不误报为 OLE；`embedded_ole_present=false`。
- 备注：两页均提取到 synthetic speaker notes。
- 字体：`Arial`、`Microsoft YaHei`（第 1 页）与主题默认 `Calibri`；系统字体启发式未报告缺失。没有内嵌字体。
- 元数据：标题/作者/主题/关键词/创建与修改时间来自 `docProps/core.xml`。`docProps/app.xml` 中 `Slides=0`、`PresentationFormat=On-screen Show (4:3)` 来自 python-pptx 默认模板、与内容（3 页、16:9）不一致；分析只按原值记录，**不得把 app.xml 当作权威页数/尺寸**（已发现限制）。

### 6.2 PDF 样本

- `pdf_text.pdf`：2 页，均有真实文本层；字体 `/Helvetica`、`/Helvetica-Bold` 属标准 14 字体（未嵌入但非缺失）；页 1 有矢量图形操作符；逐页状态为 `visual_only`，文本仅按引用提取。损失报告：`visual_only_page`、`text_layer: extracted_for_reference_only`、`vector_graphics: flattened_visual`。
- `pdf_scanned_image.pdf`：1 页无文本层；1 个全页图像 XObject；触发 `no_text_layer` 与 `ocr_required`；OCR 未运行。
- `pdf_missing_font.pdf`：引用非嵌入、非标准 Type1 字体 `G03MissingFont`；`missing_font` 警告，渲染使用替代字体。
- `pdf_external_links.pdf`：2 个 `/URI` 链接注释被检测；查询串脱敏为 `?[redacted]`，`fetched=false`；损失项标记 `blocked_not_fetched`。
- `pdf_encrypted.pdf`：`is_encrypted=true`，在读取页之前拒绝，未尝试解密。
- `pdf_corrupt.pdf`：缺少 `%%EOF`，解析前拒绝。
- `pdf_over_limit_pages.pdf`：120 页，超过实验上限 100 页，读取页树前拒绝。

### 6.3 安全拒绝行为（实际输出）

| 样本 | 拒绝码 | 实际 detail（摘要） | 原件/执行状态 |
|---|---|---|---|
| pptx-embedded-ole | embedded_ole | `embedded OLE object detected: ['ppt/embeddings/oleObject1.bin']; never activated, rejected` | 未激活、未渲染 |
| pptm-macro-indicator | macro | `macro-enabled content detected (kind=pptm, vba_parts=['ppt/vbaProject.bin']); never executed, rejected` | 未执行、未用 Office 打开 |
| pptx-corrupt | corrupt | `invalid ZIP central directory: BadZipFile: File is not a zip file` | 未解析 |
| pptx-zip-bomb | zip_bomb | `ZIP uncompressed total 67109065 bytes exceeds limit 33554432` | 未读取成员、未解压 |
| pptx-path-traversal | path_traversal | 列出 `../../../../g03_traversal_probe.txt`、`ppt/../../../escape.txt`、`/absolute/path.txt` | 未解包、未写入磁盘 |
| pptx-malicious-xml | xml_dtd_entity | `XML DTD/ENTITY declaration found in: ['ppt/slides/slide1.xml']` | 任何 XML 解析前拒绝 |
| pdf-encrypted | encrypted | `PDF is encrypted; this experiment rejects it without attempting decryption` | 未解密、未读取页 |
| pdf-corrupt | corrupt | `PDF is truncated or lacks the %%EOF marker` | 未解析 |
| pdf-over-limit | over_limit_pages | `PDF page count 120 exceeds experiment limit 100` | 未提取文本 |

自动化测试额外验证：

- 用 `socket.socket` 与 `urllib.request.urlopen` 打桩抛错后分析两个外链样本，仍成功完成且所有 `fetched=false`，证明分析路径未联网；
- 外链目标脱敏不包含查询串/userinfo（测试断言结果 JSON 中不含 `session_id` 或合成查询值）；
- 路径穿越样本不产生磁盘文件；ZIP 炸弹/穿越/恶意 XML 在解析前拒绝；
- 渲染策略对拒绝样本返回不允许；宏/OLE 样本从未传给渲染器；
- 重新生成全部样本到临时目录，16 个文件的 SHA-256 与当前 manifest 完全一致（确定性）；
- manifest 与文件字节数/SHA-256 一致；测试前后文件未被修改。

### 6.4 字体与渲染结果

- 缺失字体：
  - PPTX：`G03 Missing Font` 未内嵌、系统注册表启发式未发现；PowerPoint 渲染时自行替换字体；原始字形度量/wrapping 未验证。
  - PDF：`G03MissingFont` 非嵌入非标准 14；PDFium 使用替代字体渲染；同样未验证原始字形。
- 实际渲染（参考基线，不是产品渲染器）：
  - `pptx-content`：PowerPoint 16.0 COM 导出 PDF + 3 张 1280×720 PNG（第 3 页隐藏页也被导出；这是 PowerPoint 行为，不代表隐藏页导入结果）。输入文件渲染前后 SHA-256 一致。
  - `pptx-missing-font`：1 页 PNG 导出；输入文件渲染前后一致。
  - `pdf-text`：PDFium 渲染 2 页（893×1263）；`pdf-scanned-image` 1 页；`pdf-missing-font` 1 页；`pdf-external-links` 1 页。
  - 10 个样本 `not_rendered`：9 个安全拒绝样本 + 1 个外链 PPTX（为避免 PowerPoint 解析外部关系，按策略不打开）。
- 代表性产物与哈希（全部见 `outputs/render-probe.json`）：
  - `outputs/renders/pptx/pptx-content/png/幻灯片1.PNG`：`886f13c36cc3b2c7a6cfc16bc6c52eed889f84f4a6c4505d3f4add2b22fafbba`
  - `outputs/renders/pptx/pptx-content/powerpoint-export.pdf`：`27802d3c76a3f6e454ecf5f51983ffd85ca0e41d6482e367f49cc6e2725b9be0`
  - `outputs/renders/pptx/pptx-missing-font/png/幻灯片1.PNG`：`b1f869037a5c2ef73350fd5501e82bddfaea32078377abfb93c6b7cfac80f6df`
  - `outputs/renders/pdf/pdf-text/page-001.png`：`b30ac8f258c105bf52ca7e863ccd07541dac3aff72caf5eb34077c61ee419f06`
  - `outputs/renders/pdf/pdf-scanned-image/page-001.png`：`532dc0781e1de6b95f27201a7cdf9e80a477ee3c72a692ba55b70255c401c949`
  - `outputs/renders/pdf/pdf-missing-font/page-001.png`：`357baab5cf8abcc266d4c52529fe21ec4776e72b89b09750a721c9223a98ac3f`
- 渲染器结论：`approved_page_renderer=null`（PPTX/PDF 均未完成产品选型）；`libreoffice_available=false`；本机 PowerPoint COM 只是本地已授权桌面参考；PDFium 只是实验参考。**`full_pptx_support_claimed=false`：不声明完整 PPTX 支持。**

### 6.5 工具/依赖与证据

- 实际渲染/分析工具版本与许可见 `outputs/render-probe.json` 的 `tool_probe`；依赖锁见 `experiments/g03_docs/requirements.txt`。
- 主要证据文件：
  - `experiments/g03_docs/fixtures/manifest.json`
  - `experiments/g03_docs/outputs/analysis.json`
  - `experiments/g03_docs/outputs/render-probe.json`
  - `experiments/g03_docs/outputs/unittest.log`（21 tests OK）
  - `experiments/g03_docs/outputs/generate.log`、`analyze*.log`、`render-probe.log`、`boundary.log`
  - `experiments/g03_docs/outputs/renders/` 与 `generated_assets/`
  - 实现与说明：`experiments/g03_docs/scripts/*.py`、`render_pptx.ps1`、`README.md`

## 7. 失败、异常与未测项

执行过程中实际遇到并修复的问题：

1. ReportLab `drawImage` 不接受 `BytesIO` 直接作为图像源，生成扫描页 PDF 失败；改为用 `ImageReader` 包裹生成的 JPEG 后通过。
2. 首次确定性检查发现 `pptx_content.pptx` 每次生成哈希不同；根因是内嵌图表 xlsx 的 `docProps/core.xml` 带当前时间。已对嵌入 xlsx 做固定时间戳/时间归一化，复测 16 个样本全部确定。
3. 清理脚本参数时引入 `render_probe.py` 的 `NameError: power_shell is not defined`，导致一次渲染探测 exit 1；修复后重跑渲染与测试均 exit 0。

未测/未完成项（均保留，不写成通过）：

| 项 | 原因/现象 | 影响 | 处置 |
|---|---|---|---|
| 真实导入实现与可编辑重建 | 本切片只做分析，未实现 DocumentIR/ImportReport/模板往返 | 不能证明“可编辑”“mixed”真实产物或产品级损失报告 | 保留为后续实现任务 |
| 完整 PPTX 支持 | 无可靠/可分发无头页面渲染器；仅本地 PowerPoint COM 参考 | 不能声明完整 PPTX 保真或视觉等价 | 已显式声明未声明完整支持；需渲染器选型/授权评审 |
| SmartArt | 未生成专门 SmartArt 样例（仅有图表/形状/媒体/动画） | SmartArt 扁平化和损失报告未实测 | 记为 not_run；代码有检测分支但无 fixture 证据 |
| 音频/动画播放 | 只提取存在性与 timing/效果节点数量 | 未验证播放、时间轴、AnimationSpec 映射 | 记为 not_run |
| 真实外部样本与授权字体 | 未获授权使用真实作品/专有字体样本；未下载 | 合成样本不能覆盖真实世界复杂度与字体授权 | 记为外部前置；不得用合成样本冒充真实保真 |
| OLE 真实载荷/Office 加密 OOXML/签名 | 仅有合成 Package OLE 占位、宏占位、PDF 加密；旧式 OLE 容器仅做拒绝路径 | 真实宏/OLE/加密 OOXML 行为未验证 | 记为 not_run |
| PDF 递归对象/附件/JavaScript/CJK 文本层 | 未生成对应 fixture；CJK PDF 文本层未测（PPTX 有中文文本提取） | 对复杂 PDF 和 CJK 提取的覆盖不足 | 记为 not_run |
| OCR | 扫描 PDF 明确标记需独立 OCR；未安装/未运行 OCR | 扫描页无可编辑文本 | 按设计 OCR 是独立 Job；本切片未运行 |
| 像素级视觉对照 | 只产出基准图，无 diff oracle/阈值 | 不能证明渲染/导入保真 | 记为 not_run |
| 性能/资源/COM 超时/清理 | 仅验证小样本限制与超限拒绝，未做极限压测或 COM 超时后清理压测 | 资源耗尽与进程清理未验证 | 记为 not_run |
| 生产依赖审计/SBOM | 仅记录实验依赖许可；未形成生产 SBOM/许可结论 | 不能把实验依赖当作生产选型 | 留待 S0.5/发布流程 |

另外发现：`pptx-content` 的 `docProps/app.xml` 带模板默认值（`Slides=0`、4:3），与实际 3 页/16:9 不一致；分析按原值报告，不能将 app.xml 当作权威页数/尺寸。

## 8. 许可、安全与隐私

- 样本与合成资产（PNG/JPEG/WAV/音频图标）均由本仓库脚本生成，项目自有；没有下载或嵌入第三方样例、第三方图片/音频/字体。Pillow 内置默认字体仅用于生成扫描图像素，不单独分发字体文件；未使用 Noto/Segoe/SimHei 等字体的文件。
- 实验 Python 依赖从公开 PyPI 安装到被 gitignore 的隔离 venv，许可单独记录在 `requirements.txt` 与 `outputs/render-probe.json`；**不是**生产依赖或发布 SBOM 结论。
- PowerPoint COM 是本机已授权 Office 的本地参考渲染，不随实验提交二进制；生成的 Office 渲染图仅作本实验证据，若对外分发需另行评估 Office 输出/字体使用政策。
- 外部链接使用 `.invalid` 保留域；分析器脱敏 userinfo/query/fragment 且不发起网络请求；测试用打桩证明外链样本分析过程未使用网络。合成查询串不是真实密钥。
- 宏/OLE 占位样本从未执行/激活；恶意 XML 样本在 DTD/ENTITY 被检测后即拒绝，从未交给 XML 解析器；PPTX 渲染仅对白名单样本、关闭宏自动化、只读打开；原文件渲染前后哈希一致。
- 外部目标、恶意样本、失败与未测项均保留，未删除；未修改共享的 `registry.yaml`、`plans/G03.md`、G01/G02 或 OpenSpec tasks，未 commit/push。

## 9. 架构漂移自查

1. **架构偏移**：无。全部代码/夹具/输出位于 `experiments/g03_docs/`；不新增生产层级、组件、Runtime、服务、数据库或第二事实来源。
2. **职责越界**：无。分析 Harness 只做实验解析与证据，不实现导入用例、Job、Policy 或项目状态写入。
3. **状态双写**：无。实验输出只是文件证据，不写 Project/Revision/Asset/Job 等正式状态；原件不被修改。
4. **循环与反向依赖**：无。脚本只依赖实验 venv；未引用生产代码；`check-boundary.mjs` 通过（生产 manifest 0 个，检查 vacuous）。
5. **重复实现**：无。只有一套实验分析逻辑；临时探针脚本已删除；没有形成第二个默认 Importer。
6. **过度设计**：无。没有引入框架/事件总线；实验局部限制声明为临时 guard，不作为产品契约。
7. **技术路线变化**：无生产路线变化。PowerPoint COM/PDFium 明确为本地参考探测而非选型结论；产品页面渲染器仍需后续评审（必要时 ADR）。
8. **边界与证据**：范围保持在 G03 实验区；Base/S/D/G/P1 边界未改变；未勾选任务、未改发布门禁；样本哈希、命令、实际输出、损失、安全拒绝、许可与未测项均已记录。

## 10. 结论与下一步

- **结论**：本切片（合成样本集 + 安全分析 Harness + 参考渲染探测 + 21 项测试 + 报告）已完成并保留；安全拒绝行为、外链不抓取/脱敏、原件不可变和确定性生成有实际运行证据。**G03 整体未通过，任务 `build-base-v092#1.4` 未勾选**；没有声明完整 PPTX 支持，也没有把合成分析结果当作真实导入证据。
- **完整 G03/任务 1.4 的剩余条件**：
  1. 页面渲染器选型/许可评审：选择可分发、无头、许可可接受的 PPTX/PDF 渲染方案，或明确缩小声明范围（当前 LibreOffice 不存在，PowerPoint COM 只能作本机参考）。
  2. 获得授权后补充代表性真实 PPTX/PDF/字体样本及可分发基准视觉，补齐 SmartArt/OLE/加密 OOXML/递归 PDF/CJK PDF 等样例。
  3. 真正的导入实现与 `DocumentIR`/`ImportReport`（后续 Base 实现任务）；本切片只提供分析能力。
  4. 视觉 diff oracle、OCR Job、动画/音频播放与映射验证、性能/资源/超时清理测试。
- **需要 ADR/设计修订**：本切片无核心架构变更；产品页面渲染器路线和 Office COM 是否允许作为研发参考属于后续评审事项，若改变默认渲染器/发布边界需按 ADR 流程记录。
- **证据入口**：`experiments/g03_docs/README.md`、`experiments/g03_docs/fixtures/manifest.json`、`experiments/g03_docs/outputs/analysis.json`、`experiments/g03_docs/outputs/render-probe.json`、`experiments/g03_docs/outputs/unittest.log`。
