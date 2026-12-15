# G01 R1 text probes (supplementary)

Supplementary HyperFrames snapshot probes for the R1 text check. They are not
part of the R1 RenderSpec project (`../spike-project-r1-text/`); they isolate
font-fallback ordering, emoji color, and missing-glyph (tofu) behavior.

Rows in `index.html` (1920x1080, `#102030` background, 72px white text):

| Row id | Font stack | Text | Purpose |
|---|---|---|---|
| `noto-only` | Noto Sans SC only | `Noto only: 自动 Emoji 回退: 😀 🎬 ✅` | Shows Chrome's own system fallback when no explicit fallback is declared |
| `symbol-first` | Noto Sans SC → Segoe UI Symbol → Segoe UI Emoji | same emoji line | Matches the spec's fallback order; Symbol's monochrome emoji glyphs win |
| `emoji-first` | Noto Sans SC → Segoe UI Emoji → Segoe UI Symbol | same emoji line | Shows color emoji when the emoji font is ordered first |
| `normal` | spec stack | `正常: 自动视频 ABC 123 ★` | Baseline glyphs (all covered by Noto Sans SC) |
| `missing` | spec stack | `缺字: U+FFFF U+10FFFF U+0378` (set via JS escapes) | Codepoints absent from all three fonts; Chrome renders tofu |
| `symbols` | spec stack | `符号: ☺ ✔ ✉` | Non-emoji symbols absent from Noto; Segoe UI Symbol supplies them |

Local font copies are ignored by `.gitignore` and are the same files/hashes as
in `../spike-project-r1-text/README.md`. The `/scripts/probe_font_usage.cjs`
supplementary probe served both projects over loopback in system Chrome and
used CDP `CSS.getPlatformFontsForNode` to confirm the font families actually
used for each row.
