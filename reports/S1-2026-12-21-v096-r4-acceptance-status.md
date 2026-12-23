# V0.9.6 R4 acceptance status (V096-T01–T08)

> 日期：2026-12-21
> 结论：**V096-T01～T08 均未整体通过**。本文件只汇总已复现的证据与剩余缺口，不更改 OpenSpec 勾选。
> 当前构建：`e80ef33eda6140782c2dcb165b0e00bebbb78db04323e3175b917563ff191f0b`（25,716,162 字节，桌面重建 5m03s）
> 前端测试：**165 passed / 0 failed**；OpenSpec strict：**8 passed / 0 failed**；Rust 全量基线：上次 381 passed / 0 failed / 2 ignored（本轮未重跑）。

| 验收 | 场景 | 已验证证据 | 仍缺 / 状态 |
|---|---|---|---|
| V096-T01 | 草稿保存回执、重启恢复、B 项目隔离、磁盘满保留输入 | 真实 GUI：草稿自动保存 seq 2→3、3→4 等；“已保存/草稿已存本机·未采用”；重启恢复项目 Revision 与草稿；真实 A/B 双窗口草稿冲突与恢复；Node 测试：debounce/flush、失败保留输入与恢复副本、回执丢失对账、切项目等在途保存竞争、项目位置隔离 | 磁盘满真实桌面故障注入未运行（仅 io 错误分类单测/契约）；本项 **部分证据，未整体通过** |
| V096-T02 | 双窗口冲突、过期/锁定/事务中断、回执丢失、同键重试 | 真实 GUI：窗口 A seq 5→6 后，窗口 B 旧 seq 5 保存得到 draft_conflict；显示“序号冲突…未静默覆盖…”；输入保留；修复“刷新草稿”按钮后：刷新 seq 6、输入保留、再保存成功 seq 7；Node：回执丢失对账、in-flight 保存切项目等待、版本化回执；此前 Rust 契约级测试 | 锁定/事务中断在同键重试下的完整 DB 快照证据未重跑；**部分证据，未整体通过** |
| V096-T03 | 命名版本副本、归档/回收站、旧库迁移与备份恢复 | 真实 GUI：保存命名版本 `送审前-验收-20261221 · rev-a8fc2c4f5ffd-6`，恢复为独立副本并显示独立名称 `送审前-验收-20261221（副本）`；项目备份生成真实 JSON；Node/contract：命名版本、恢复副本、备份契约 | 归档/回收站真实 GUI 路径、旧库迁移/备份恢复完整端到端未在本次重验；**部分证据，未整体通过** |
| V096-T04 | 共享资产、同名异内容、越权、撤权与保留根 | 此前 Rust contract 测试（asset attach/detach/scope/revoke/content gc 根集，见既有报告）；真实 ffprobe probe 成功产出 media_probe artifact | 真实素材导入需用户交互确认 `autov-approve import-file`（CONFIRM 访问/使用权）；因此真实 GUI 共享资产/撤权/保留根路径 not_run；**未整体通过** |
| V096-T05 | 四视图切换、目标失效、迟到预览、纯导航不改 Revision/指纹 | 真实 GUI：创作方案→动画编辑→时间轴→脚本分镜切换，四次头部均 Revision 9；选中文本/场景/动画 Inspector 联动；真实选择缺失对象回退测试（单测）；Node：revision 加载/选区恢复/迟到回执隔离 | 2026-12-23 新增 app 视图切换指纹单测：记录 Host revision composition 的规范 JSON SHA-256，遍历创意方案/故事板/动画/时间线切换后 SHA-256 相同、getRevision 仅增加一次显式复核读取、previewChange/adoptProposal 零调用、revisionId 仍 r7；不变量已补单独自动化证据；missing restored object 目标失效 app 测试已断言 previewChange/adoptProposal 零调用并回退绑定场景、写恢复选区提示；仍非每个视图×每种失效组合逐一枚举，**部分证据，未整体通过** |
| V096-T06 | 选区/助手修改、迟到结果隔离、取消保留手稿、关闭 AI 零推理 | 真实 GUI：本地 OpenAI 兼容传输桩（不是真实模型）启用→通俗化→建议→采用为候选文本→候选抽屉“影响 1 个对象/采用候选”→采用 Revision 6→7；手工文本编辑 Revision 7→8；取消候选显示“候选已取消，草稿保留”且 Revision/已采用文本不变；AI 未配置时不发请求；Node：applied 后 source 改写不误判 stale、stale 规则、选区替换/迟到隔离 | 真实本地模型的质量/延迟/失败/超时证据未运行；**部分证据，未整体通过** |
| V096-T07 | 检查计数/清单一致、定位、过期重查、缺证据与审阅分离 | 真实 GUI：规则集 v096-check-v1、输入摘要、逐 scope coverage、草稿预检 `draft.base_stale`、复查“问题仍存在”；修复状态误报后显示“检查覆盖不完整，尚未全部验证”；检查计数与清单一致；Node：checks 检查面板/定位 target 映射/状态分支测试 | 真实可定位的 scene/layer 检查问题（asset.production_representation）需要本地 asset fixture 导入，因 trusted approval 确认未运行；**部分证据，未整体通过** |
| V096-T08 | 草稿+V4/V5 并存时固定 V4 导出、空项目阻断、V5 不继承验收 | 真实 GUI：Revision 8 准备导出显示未采用草稿 1 份；继续导出“已绑定 Revision 8 / 忽略草稿 1 份”；改到 Revision 9 后仍显示“已绑定 Revision 8”；export_head_changed 后显示“版本已变化，请重新选择导出版本”（修复 reloadChecks 清空 feedback 后）；重新准备导出→已绑定 Revision 11；Node：export prepare/confirm/head_changed 恢复测试 | 空项目导出阻断（单测/契约有）、真实产物与 V5 不继承验收的渲染/交付 E2E 未运行；**部分证据，未整体通过** |

## 当前 not_run / 阻塞

- 真实桌面磁盘已满故障注入（V096-T01）。
- 真实 assets fixture 导入（autov-approve import-file 需用户在真实终端手动输入 CONFIRM）及其检查定位/权限路径（V096-T04/T07）。
- 真实本地模型推理质量/延迟/超时（V096-T06）。
- 真实媒体（PNG/MP4）桌面解码/播放与 Range 播放验证。
- 真实渲染产物/验收记录、V5 不继承验收（V096-T08）。
- 完整读屏语义逐控件核对；两窗口并发已做草稿冲突子项，其余并发写入组合未覆盖。

## 关键真实 GUI 验收记录

详细步骤与原始树文本证据见 `reports/S1-2026-12-21-v096-r4-real-gui-acceptance.md`。
相关提交：`114c3ee`（project_create/draft epoch）、`0cdad16`（检查状态文案）、`741bedd`（项目作用域回执）、`afadf33`（AI applied/CORS）、`31ea7b2`（恢复副本命名）、`f03a73f`（回执丢失对账）、`f0342ac`（冲突刷新草稿）、`6037fe8`（export_head_changed 提示保留）、`9e2860b`（助手手工预演焦点衔接）。
