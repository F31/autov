# 视图人工验收清单（模板）

> 用法：复制本文件到 `reports/ui-audits/<YYYY-MM-DD>-<主题>-acceptance/`，按视图填写。无法用证据支撑的条目保持 `[ ]` 并写明原因。判定标准见 `reports/ui-audits/README.md`。

批次：<YYYY-MM-DD> <变更/批次名称>
视图：<视图名>（状态：<深色/浅色/视图变体/浮层>）
证据：`reports/evidence/.../<state>.png`、`axe-report.json[state]`、`keyboard-audit.json[state]`、`contrast-audit.json[state]`、`report.json[state]`
复核人/日期：<name / YYYY-MM-DD>

## A. 通用验收（方案 §9）

| # | 条目 | 结果 | 证据 / 备注 |
| --- | --- | --- | --- |
| A1 | 首屏无 `scene-*`、`job-*`、`plan-*`、`track-*`、`asset-*`、`acceptance-*`、`rule_set`、`input_digest` 等内部标识作为标题或正文；技术标识仅在可展开的「技术详情」中出现 | [ ] | `report.json.<state>.rawIds` = ；目视复核： |
| A2 | 视图内存在且仅存在一个主按钮（`primary`）；其他动作为次级/图标/文本按钮 | [ ] | 主按钮名称： ；其余动作： |
| A3 | 每个入口回答 R4 指南规定的问题；左栏取用、中栏主内容、右栏当前选区编辑，职责不重叠 | [ ] | |
| A4 | 空/加载/失败/降级四态均有布局，无需滚动即可见标题与下一步 | [ ] | 已覆盖的状态： ；未覆盖： |
| A5 | 1440×900、1280×820、960×640 三档布局无横向溢出、无重叠、无 10px 以下正文 | [ ] | `report.json.<state>.docOverflowX` = ；`overflowNodes` = |
| A6 | 深/浅主题、中/英文同步可用；新增文案有 en 对应键 | [ ] | `i18n.test.mjs` 键集合一致；浅色截图： |
| A7 | 键盘可完整操作；焦点可见；`data-focus-key` 稳定；axe 0 违规 | [ ] | `keyboard-audit.json`：focusable / reached / unreached / outlineMissing / unnamed；`axe-report.json` violations = |
| A8 | 无假数据：不可用能力明确标注或隐藏，不绘制未接入的控件 | [ ] | |

## B. Phase D 专项（方案 §7 / §8）

| # | 条目 | 结果 | 证据 / 备注 |
| --- | --- | --- | --- |
| B1 | 正文与导航主标签无 10px 字号；10px 仅用于时间刻度或徽标数字 | [ ] | `styles.css` 10px 保留项： |
| B2 | 文本与 Badge 对比度达标（≥4.5:1；大文本 ≥3:1），浅色主题逐页复核 | [ ] | `contrast-audit.json.<state>` failures / complexBelow： |
| B3 | 图标按钮均有 `aria-label` 或可见文本等价物 | [ ] | `keyboard-audit.json` interactiveUnnamed = |
| B4 | 浮层：初始焦点进入浮层；模态抽屉 Tab 陷阱不逃逸；Esc 与关闭按钮后焦点返回触发按钮 | [ ] | `keyboard-audit.json.overlayFocus` 条目： |
| B5 | 长任务进度有 `aria-live` 礼貌播报且终态不重复播报 | [ ] | `job-progress-live` 节点： |
| B6 | 动效：交互态 120ms / 浮层 180ms；`prefers-reduced-motion` 下全部降级 | [ ] | `motion-audit.json` normal / reduced： |

## C. 结论

- 结论：[ ] 通过 / [ ] 有条件通过（列遗留） / [ ] 不通过
- 遗留问题与阻塞：
- 关联报告：
