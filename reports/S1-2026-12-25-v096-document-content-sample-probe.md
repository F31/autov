# 文档内容提取真实样本 probe（2026-12-25）

## 样本范围

对以下目录递归读取 `.pdf` / `.docx` / `.pptx`，不复制样本、不执行宏、不访问外链：

- `E:\work\2026\服务器`
- `E:\work\2026\友商资料\灵雀云`
- `E:\work\2026\产品管理\服务器\彩页`

共发现 **182** 个路径，其中 4 个是 Office `~$...pptx` 临时锁文件（165 bytes，均 not_detected）。
按真实文档计入 **178** 个：

- PDF 60
- DOCX 42
- PPTX 76

## 默认限制下的结果

当前 `DocumentContentExtractor` 默认 bounds：

- 源文件 64 MiB
- PDF/PPTX 最大 256 页/张
- ZIP entries 2048
- XML entry 4 MiB
- 每 PDF 页文本 8 MiB
- 每 PPTX slide 512 段

默认限制下：

- **174 / 178 成功**（约 97.8%）
- 2 PDF error：页数 6866、1321，超过 256 页限制
- 1 PDF too_large：103,137,752 bytes（约 98.4 MiB）
- 1 PPTX too_large：118,573,673 bytes（约 113.1 MiB）
- 4 个 `~$` 临时文件 not_detected，不计入真实文档失败
- 无 panic / 无进程崩溃
- 全量 debug probe 墙钟约 35.8s（不含 2 个 64MiB 上限之外文件和 4 个锁文件）

按类型的成功质量（仅成功样本）：

- PDF 57 ok
  - 55 有 extractable text，2 完全无可提取文本
  - 50 lossless，7 个文档记录 MissingText（合计 35 页缺失）
  - outline/title/notes 0（PDF 不做页面结构还原，定位为页/段落文本）
  - text blocks: median 577，最大 14564
- DOCX 42 ok
  - 42 有正文 text block；text blocks median 74.5
  - 5 有 outline，5 title present
  - 23 lossless；19 有 UnsupportedObject loss（comments/footnotes/endnotes 未提取）
- PPTX 75 ok
  - 75 有 outline 和 text blocks，median 68
  - 49 有 notes
  - 4 title present（许多文件的标题是普通文本框而非 `title/ctrTitle` placeholder）
  - 0 loss
  - notes median 1，最大 42

## 放宽上限的受控实验（未设为默认）

临时将源上限改到 128 MiB、页上限改到 8192，仅跑此前 4 个超限样本：

- 4 / 4 成功
- 6866 页 PDF：236.0s，299,896 个 text block（debug 构建）
- 1321 页 PDF：38.5s，11,508 个 text block
- 103 MiB PDF：19.4s，16,219 个 text block
- 118 MiB PPTX：1.1s，2053 个 outline/text block，20 notes

结论：放宽后能处理成功，但单个 6866 页 PDF 在 debug 下约 4 分钟并产生高量
text blocks，不适合无条件提升为默认限制。默认仍保留 64 MiB / 256 页，错误信息
区分 empty page tree 与 page count limit；未来应以显式分页/分段导入、按需读取
页码区间或可配置限额来处理超大文档，而不是放宽全局默认。

## 样本发现

1. PDF 的 7 个 MissingText 是扫描或无可提取文本；OCR 不在本轮内容提取范围内。
2. DOCX 只有 5/42 有显式 Heading/outlineLvl；很多文档只有普通段落或视觉排版，不能伪造 title/outline。
3. PPTX 的标题多来自普通文本框；title placeholder 少，title_present 低不等于解析失败，outline/text 已提取。
4. `~$` 锁文件不是有效文档，应忽略而不是误报失败。
5. 超限是资源限制而非损坏；需要单独的分段/页码选择设计，不能默认为无限读取。

## 证据

原始 probe JSON（不进入 git，位于 target）：

- `target/doc-content-probe.json`（默认 64MiB/256 的 182 条结果）
- `target/doc-content-probe-summary.txt`（按类型统计）
- `target/doc-content-limit-probe.json`（128MiB/8192 的 4 个超限 + 4 个锁文件结果）

该 probe 只读样本，不启动项目/Revision/Plan/Job，不输出样本内容到仓库。
