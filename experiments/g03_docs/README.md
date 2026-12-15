# G03 文档导入分析实验区

本目录是 S0 任务 `build-base-v092#1.4`（G03）的隔离实验区，只做**文档分析切片**：合成样本、内容类型识别、文本/元数据提取、逐页状态与损失候选、安全拒绝和当前工具可渲染性探测。

它不是生产 ImportAdapter，不产生正式 `DocumentIR`、`ImportReport`、`Project`、`Revision`、`Analysis` 或 `Job`，也不构成真实导入验收证据。实验代码不被生产应用引用。共享文件（`experiments/registry.yaml`、`experiments/plans/G03.md` 等）不在本目录修改范围内。

## 目录

```text
experiments/g03_docs/
├── requirements.txt          # 仅实验用、已锁定的 Python 依赖
├── .gitignore                # 忽略 .venv/、缓存、临时目录
├── fixtures/                 # 16 个合成样本 + manifest.json（哈希/来源/许可/预期）
├── scripts/
│   ├── g03_common.py         # 实验局部限制与元数据常量
│   ├── generate_fixtures.py  # 生成全部合成样本
│   ├── analyze.py            # 内容识别、提取、逐页状态、损失与安全拒绝
│   ├── render_probe.py       # 渲染探测与渲染产物
│   └── render_pptx.ps1       # PowerPoint COM 参考渲染（仅白名单样本）
├── tests/test_analysis.py    # 21 项 unittest
└── outputs/
    ├── analysis.json         # 实际分析结果（已合并渲染探测）
    ├── render-probe.json     # 工具版本、渲染策略、逐页渲染结果与哈希
    ├── analyze*.log / generate.log / render-probe.log / unittest.log / boundary.log
    ├── generated_assets/     # 合成的图片、扫描页、WAV、音频图标
    └── renders/              # 实际渲染产物（PNG / PowerPoint 导出 PDF）
```

## 样本与来源

**所有样本均为本仓库脚本生成的合成数据**，不含第三方样本、第三方图片、音频或字体文件，也不下载任何受许可限制的文档。来源与许可写入 `fixtures/manifest.json`，为 "self-authored synthetic / project-owned synthetic test data"。

| ID | 文件 | 用途 | 分析结论 |
|---|---|---|---|
| pptx-content | `pptx_content.pptx` | 文本、中文文本、形状、表格、图片、原生图表、内嵌音频、备注、淡化转场、点击触发出现动画、隐藏页 | `accepted`；3 页（mixed/mixed/editable），损失候选见报告 |
| pptx-missing-font | `pptx_missing_font.pptx` | 引用不存在的字体族 `G03 Missing Font` | `accepted_with_warnings`；缺失字体进入问题/损失清单 |
| pptx-external-link | `pptx_external_link.pptx` | 外链超链接 + 外链图片关系（`.invalid` 目标，带合成查询串） | `accepted_with_warnings`；不抓取、URL 查询串已脱敏，不交给渲染器 |
| pptx-embedded-ole | `pptx_embedded_ole.pptx` | 合成 Package OLE 对象（非可执行载荷） | `rejected`（`embedded_ole`） |
| pptm-macro-indicator | `pptm_macro_indicator.pptm` | 宏启用内容类型 + 占位 `vbaProject.bin`（不是有效 OLE，无宏代码） | `rejected`（`macro`），永不执行/打开 |
| pptx-corrupt | `pptx_corrupt.pptx` | ZIP 头后接确定性垃圾，无中央目录 | `rejected`（`corrupt`） |
| pptx-zip-bomb | `pptx_zip_bomb.pptx` | 64 MiB 全零成员高度压缩，超过预扫描上限 | `rejected`（`zip_bomb`） |
| pptx-path-traversal | `pptx_path_traversal.pptx` | 成员名含 `../../`、绝对路径、`ppt/../../../` | `rejected`（`path_traversal`），不落盘解包 |
| pptx-malicious-xml | `pptx_malicious_xml.pptx` | slide1.xml 中含 DOCTYPE + 外部 ENTITY + 实体引用 | `rejected`（`xml_dtd_entity`），解析前拒绝 |
| pdf-text | `pdf_text.pdf` | 2 页真实文本层、矢量图形、双栏页面 | `accepted`；逐页 visual_only，文本仅作引用提取 |
| pdf-scanned-image | `pdf_scanned_image.pdf` | 单页整页扫描式栅格图，无文本层 | `accepted_with_warnings`；无文本层、需独立 OCR（未运行） |
| pdf-missing-font | `pdf_missing_font.pdf` | 非嵌入、非标准 Type1 字体 `G03MissingFont` | `accepted_with_warnings`；缺失字体 |
| pdf-external-links | `pdf_external_links.pdf` | 两个 `/URI` 链接注释（`.invalid`，合成查询串） | `accepted_with_warnings`；不抓取、查询串已脱敏 |
| pdf-encrypted | `pdf_encrypted.pdf` | ReportLab 128-bit 加密 PDF（非空用户/所有者口令） | `rejected`（`encrypted`），不尝试解密 |
| pdf-corrupt | `pdf_corrupt.pdf` | 合法 PDF 截断到 55%，缺 `%%EOF`/xref | `rejected`（`corrupt`） |
| pdf-over-limit | `pdf_over_limit_pages.pdf` | 120 页，超过实验局部上限 100 页 | `rejected`（`over_limit_pages`） |

实验局部限制（非产品合同值，见 `scripts/g03_common.py`）：ZIP 最多 256 项、解压总量 32 MiB、压缩比上限 100x（仅统计 ≥1 MiB 成员）、PPTX 最多 200 页、PDF 最多 100 页、单 XML 部件最多 16 MiB。

## 工具可用性

- **LibreOffice/soffice**：本机不存在；没有测试无头开源 PPTX 渲染器。
- **Microsoft PowerPoint**：本机已安装 Office 16.0，COM 自动化可用；仅对白名单样本用只读/无窗口/`AutomationSecurity=3`（禁用宏）导出 PDF/PNG 作为**参考基线**。这是本地已授权桌面应用，不是可分发或无头安全的产品渲染器。
- **PDFium（pypdfium2 5.0.0）**：可对 PDF 页面栅格化，不执行 PDF JavaScript、不跟随链接注释。仅为实验参考，不代表产品渲染器选型完成。
- **WPS**：本机存在，但本实验未探测、未使用，不记录为可用渲染器。
- **缺失工具**：`pdftoppm`、`mutool`、`gs` 均不存在。

依赖与许可（仅实验，不进入生产依赖）：

| 包 | 版本 | 许可 |
|---|---|---|
| python-pptx | 1.0.2 | MIT |
| pypdf | 6.1.1 | BSD-3-Clause |
| reportlab | 4.4.4 | BSD |
| pypdfium2 | 5.0.0 | BSD-3-Clause / Apache-2.0 / 随附 PDFium（BSD-3-Clause） |
| Pillow | 13.0.0 | MIT-CMU |
| lxml | 6.2.1 | BSD-3-Clause |
| XlsxWriter | 3.3.6 | BSD-2-Clause |
| charset-normalizer | 3.5.3 | MIT |
| typing_extensions | 4.16.0 | PSF-2.0 |

## 分析 Harness 行为

- 类型识别：`%PDF-`、ZIP/OOXML（解析 `[Content_Types].xml` 区分 pptx/pptm/docx/xlsx 等）、旧式 OLE 复合容器（暂不支持）。
- OOXML 安全预扫描先于任何解析：成员数/解压总量/压缩比、成员路径、加密成员、XML DTD/ENTITY、宏/ActiveX/嵌入 OLE。不把归档成员解包到磁盘。
- PPTX 提取：幻灯片顺序、隐藏页、段落文本、备注文本、核心/扩展属性、形状/表格/图片计数、图表/图表关系、SmartArt/图表关系、音频/视频形状、timing/动画效果节点、转场、字体声明、主题字体、内嵌字体清单、媒体与嵌入部件清单、外部关系。
- PDF 提取：页数、页面文本、字体（嵌入/标准 14 字体/缺失）、图像 XObject、矢量操作符线索、链接注释（URI 重定向脱敏）、Info 元数据。
- 逐页状态是**分析规则给出的候选标签**，不是已实现导入后的真实 `DocumentIR` 标签：
  - PPTX：简单结构页 → `editable` 候选；含图表、媒体、动画/转场、外部链接对象等需要扁平化/未验证映射的页面 → `mixed`；只有复杂视觉对象 → `visual_only`。
  - PDF：页面视觉层优先 → `visual_only`；有文本层时仅提取文本和坐标供检索/引用。
- 损失项可定位到页/对象/部件；外部链接只标记 `blocked_not_fetched`；缺失字体标记 `font_fallback_required`；图表/SmartArt 标记 `flatten_to_visual_object`；音频/动画/转场仅记录存在性/数量，不声称已验证导入或播放。
- 安全拒绝不进入深度解析；被拒绝的样本不交给任何渲染器，宏/OLE 永不执行。
- 重渲染时对 PPTX 输入文件渲染前后做 SHA-256 校验，确认原件不变。

## 复现命令

从仓库根目录执行（虚拟环境是本地实验环境，已被 `.gitignore` 忽略）：

```powershell
python -m venv experiments/g03_docs/.venv
experiments/g03_docs/.venv/Scripts/python.exe -m pip install -r experiments/g03_docs/requirements.txt

experiments/g03_docs/.venv/Scripts/python.exe experiments/g03_docs/scripts/generate_fixtures.py
experiments/g03_docs/.venv/Scripts/python.exe experiments/g03_docs/scripts/analyze.py `
  --fixtures-dir experiments/g03_docs/fixtures `
  --out experiments/g03_docs/outputs/analysis.json
experiments/g03_docs/.venv/Scripts/python.exe experiments/g03_docs/scripts/render_probe.py `
  --fixtures-dir experiments/g03_docs/fixtures `
  --analysis experiments/g03_docs/outputs/analysis.json `
  --out experiments/g03_docs/outputs/render-probe.json
experiments/g03_docs/.venv/Scripts/python.exe experiments/g03_docs/scripts/analyze.py `
  --fixtures-dir experiments/g03_docs/fixtures `
  --out experiments/g03_docs/outputs/analysis.json `
  --render-probe experiments/g03_docs/outputs/render-probe.json

experiments/g03_docs/.venv/Scripts/python.exe -m unittest discover -s experiments/g03_docs/tests -v
node experiments/tools/check-boundary.mjs
```

`generate_fixtures.py` 对相同环境可生成字节级一致的文件（ZIP 时间戳固定、PPTX 核心属性与图表内嵌 xlsx 时间戳归一化、PDF 使用 ReportLab invariant 模式）；哈希以 `fixtures/manifest.json` 为准。回归测试会重新生成到临时目录并比对全部哈希。

## 当前实际结果（2026-12-15）

- 样本：16 个，全部由脚本生成；7 个接受（其中 5 个带警告），9 个安全拒绝。
- 单元测试：`Ran 21 tests ... OK`（exit 0）。
- 隔离边界检查：`node experiments/tools/check-boundary.mjs` 通过。
- 渲染：白名单的 2 个 PPTX 样本经本机 PowerPoint COM 导出成功（3 页 + 1 页），4 个接受的 PDF 样本经 PDFium 渲染成功；隐藏页在 PowerPoint 的 PNG 导出中也被导出（渲染器行为，不代表隐藏页导入结果）。拒绝/外链 PPTX 样本未交给渲染器。
- **完整 PPTX 支持未获声明**：没有可分发/无头的可靠页面渲染器；SmartArt 样本未生成，动画/音频播放、字体保真、像素级对照均未验证。

完整证据、逐样本结果、失败/未测项和下一步见报告：
`experiments/reports/G03-2026-12-15-document-slice.md`。

## 未覆盖 / 未测项

- 真实导入实现（DocumentIR/ImportReport）与可编辑重建未实现，不属于本分析切片。
- SmartArt 样本未生成；OLE 真实载荷、Office 加密 OOXML（CFB 容器）、数字签名未测。
- 音频/动画/转场只做存在性提取，未做播放或映射验证；未做逐页视觉像素 diff。
- 扫描页 OCR 未运行；PDF 文本坐标/阅读顺序、CJK PDF 文本层、PDF 附件/JavaScript/递归对象未测。
- 未做资源耗尽极限压测、COM 超时清理压测、跨平台字体替换验证。
- 未做可分发页面渲染器选型；PowerPoint COM 与 PDFium 仅作本地参考。
