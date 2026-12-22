# R4-P3 合同提案：视频目标更新与只读 Resolved Timeline

> 状态：**Accepted and implemented (2026-12-22)**。用户指示按推荐方案推进：UpdateProjectGoal（D1–D3）与 ResolvedTimeline（D4/D5 只读部分）均已实现并完成契约/真机验证；ResolvedTimeline 可写编辑仍明确不在本次范围。
> 日期：2026-12-22
> 依据：R4 指南 §03（四视图/选区/右侧编辑）、§05（AI/检查边界）、R4 gap plan Phase 2–3；现有 contracts/Autov Host 合同。
> 当前前端已完成：R4-UI-01/02 四视图与左栏折叠、R4-UI-03 项目条、R4-UI-04/05 创作方案/脚本分镜、R4-UI-06/07 动画 Inspector 与时间轴视觉层、R4-UI-09 反馈分层、R4-UI-11 助手固定、R4-UI-12/13/14 公共页面/图标/响应式。

## 1. 已核实的合同缺口

### 1.1 视频目标无法更新

- `contracts/autov-contracts/src/project.rs` 的 `VideoGoalSpec` 当前只有：
  - `title: String`
  - `description: Option<String>`
  - `target_fps: Option<Fps>`
  - `target_width: Option<u32>`
  - `target_height: Option<u32>`
- 不存在受众、风格、目标时长、旁白/字幕开关字段。
- `HostRequest` 没有 Goal 更新请求；`CompositionCommand` 是 Revision 侧命令，不能替代项目级 Goal 更新。
- 前端只能只读展示现有 Goal，并把其余字段标为「待接入的创作设置」。

### 1.2 时间轴没有 Host Resolved Timeline

- 现有 `timeline-model.mjs` 是前端对 Composition 的只读投影（sequential/free placement + gaps + tracks/items）。
- Host 没有解析后的 timeline 读模型；前端需要知道每段 clip 的实际开始/时长和轨道归属，目前依靠本地计算并仅在已有 composition 字段上回退展示。
- 任何 clip/track 编辑（裁切、移动、时间重绑）都没有对应 Command，不能在前端造可写时间事实。

## 2. 提案 A：`UpdateProjectGoal`

### 2.1 目标

在保持 Revision / Composition 不变的前提下，允许用户修改项目的 `VideoGoalSpec`，再回到创作方案读取真实新值。

### 2.2 最小请求/响应（建议名）

```text
HostRequest::UpdateProjectGoal(UpdateProjectGoalRequest)
  workspace_id
  project_id
  expected_metadata_version: u64
  goal: VideoGoalSpec          // 扩展后的完整目标
  actor: String
=> HostResponse::Project(Project)   // 或复用既有项目结果变体
```

建议扩展字段（均为可选、serde default，旧数据/旧 JSON 可缺省）：

- `target_duration: Option<RationalTime>`（例如 60 秒）
- `audience: Option<String>`
- `style: Option<String>`
- `narration_enabled: Option<bool>`
- `subtitle_enabled: Option<bool>`

约束：

- `title` 非空；`target_fps` 合法；宽/高 > 0；`target_duration > 0`；字符串长度和枚举值由 Goal 合同校验。
- `expected_metadata_version` 与项目当前 metadata_version 不一致时返回既有并发冲突语义，不覆盖其他人的更新。
- 只更新 Project metadata（`goal`、`metadata_version`、`updated_at_ms`），**不创建 Revision、不改 Composition、不改变 head_revision_id**。
- Actor/workspace/project 权限沿用既有项目 mutation 的检查；拒绝跨 workspace。
- API/协议升级：新增 HostRequest tag 后需提升协议版本（当前 `HOST_PROTOCOL_VERSION=12` → 13），并更新 TypeScript bridge 的 HostRequest snake_case parity 测试。
- 持久化：先核实 Goal 的存储形态；若为 JSON 列，则无需表结构迁移；若拆列，则需单独 schema 迁移与兼容说明（**待实现前核实**）。

### 2.3 UI 变更边界（实现阶段）

- R4 的创作方案面把已有真实字段变为可编辑：标题、描述、fps、画幅；新增字段只有在 Host 合同+校验落地后才开放。
- 避免假字段/假保存：保存必须调用 Host 请求；错误时保留输入并给出可操作错误。
- 保存动作是否需要走现有 `CreationProposal` 预演/采用链，还是在项目级 metadata 上直接 CAS 更新，需在设计评审中明确（见 §4 决策点 D1）。

## 3. 提案 B：`ResolveTimeline`（只读）

### 3.1 目标

为时间轴提供唯一 Host 解析结果，前端不再自行推导权威时间/轨道布局；先完成只读，后续再设计可写 clip 编辑命令。

### 3.2 最小请求/响应（建议名）

```text
HostRequest::ResolveTimeline(ResolveTimelineRequest)
  workspace_id
  project_id
  revision_id: Option<RevisionId>   // 缺省 head
=> HostResponse::ResolvedTimeline(ResolvedTimeline)
  revision_id
  duration: RationalTime
  rows: [ { track_id, kind, z_order, locked, muted, clips: [ ... ] } ]
  // clip: item_id, source_kind, source_ref (scene_id/asset_id/...), start, duration
```

约束：

- 纯只读、无持久化、无副作用；不拥有第二份时间事实。
- 解析范围仅 Composition 的 primary placement 与现有 tracks/items；缺失 audio/caption 等轨道用空 rows / coverage 说明表示，不伪造片段。
- 不返回客户端渲染/缩略图；真实媒体仍需媒体协议/后续 renderer。
- 客户端不得把 ResolvedTimeline 当作可写对象；clip/track 编辑需要后续明确的 Command 合同与 CAS/锁定校验，本提案不包含。
- 必须复用 Host 对 sequential/free placement、gap、duration 计算的同一规则，并与现有对象选择稳定 ID 对齐。

### 3.3 UI 依赖

- 当前时间轴视觉层（刻度、等比例 clip、playhead）先用真实 composition 投影；合同落地后改为读取 ResolvedTimeline，前端仅负责显示/格式化，不再重复计算权威开始时间。
- 需要 track clip 选择、旁白/字幕未绑定提示、gap 显示等能力时，以 ResolvedTimeline rows 为唯一输入。

## 4. 待批准/待决策点

| ID | 决策点 | 建议 |
|---|---|---|
| D1 | Goal 修改是直接 `UpdateProjectGoal`（metadata CAS），还是进入共享候选/预演服务 | 建议先做项目 metadata 的最小 CAS 更新；如产品要求统一“预演→采用”，需扩展 Proposal target/CAS，另立设计 |
| D2 | 扩展字段的精确名字/类型（目标时长、受众、风格、旁白/字幕布尔或枚举） | 用可选、带 serde default 的字段；先保持最小集合，避免把未定义语义塞进字符串 |
| D3 | 协议版本与兼容策略 | Host 协议 12→13；bridge parity 测试覆盖新 tag；前端旧协议显示能力缺口，不静默降级 |
| D4 | ResolvedTimeline 是否包含 UI 展示标签/覆盖状态 | 只返回稳定 ID 与时间/轨道结构，标签由 UI 根据类型本地化；避免第二份显示事实 |
| D5 | 时间轴可写编辑何时做 | 先 ResolvedTimeline 读模型；写入命令另立任务/ADR，含锁、CAS、轨道语义与测试 |

## 5. 批准后的实施顺序（建议）

1. 若 D1 选定直接 CAS：新增 `UpdateProjectGoal` 合同 + Host service + snapshot/conflict 测试 + bridge parity + OpenSpec 任务，再接入 brief 表单。
2. 若选预演/采用：先补 Proposal target/CAS/差异存储设计，再实现 Goal 编辑，不先在前端造假。
3. `ResolveTimeline`：合同/Rust 单测/Host service → bridge → 时间轴组件（替换 timeline-model 的权威计算）→ 真实 GUI 验证。
4. 所有 P3 项保持 R4 既有回归：Node 177 passed、OpenSpec 8 passed、真实 GUI 关键路径（四视图、焦点、草稿、导出绑定等）。

## 6. 当前状态与边界

- **UpdateProjectGoal 已实现（2026-12-22）**：用户指示按推荐方案推进后，采用 D1「直接 metadata CAS」、D2「最小可选字段」、D3「协议 12→13」。实际请求形状沿用既有 rename/state 的项目级 metadata 请求：`{project_id, expected_metadata_version, goal, actor}`，**不带 workspace_id**（原提案里的 workspace_id 只是建议名）。
- 已新增 `VideoGoalSpec` 可选字段：`target_duration`、`audience`、`style`、`narration_enabled`、`subtitle_enabled`（serde default 兼容旧 JSON；None 不序列化）；新增 `UpdateProjectGoalRequest`、`HostRequest::UpdateProjectGoal`、ProjectRepository.update_goal_cas（只更新 goal_json/metadata_version/updated_at_ms，不写 Revision）、core `update_project_goal` 与 service dispatch。
- 前端已接入：brief 表单（标题/描述/fps/画幅/目标时长/受众/风格/旁白/字幕）→ projectOps.goalDraft → `updateProjectGoal`；带 dirty/saving/saved/invalid/failed 状态、focus key 与 project_metadata_conflict 本地化错误。未做预演/候选；按 D1 是直接 metadata CAS 保存。
- 验证：Rust 全量 **382 passed / 2 ignored / 0 failed**（新增 UpdateProjectGoal 合约测试）；workbench Node **180 passed / 0 failed**（新增 bridge/controller/app 测试）；真实 GUI 修改目标标题/30fps/1920×1080/45s/受众/风格/旁白+字幕并保存显示“视频目标已保存”；CLI 核对 metadata_version 1→2、aggregate_version 11 与 head Revision 11 未变，全部新字段持久化。
- 构建：桌面 release 18m01s；补重建 `autov-app --bins`（Host/CLI）15m18s 后协议 13 才与桌面匹配；最新 zip 25,734,652 字节，SHA-256 ab7ecb8b25d9ba2aa973cc4e41e5f808ede5a7fe6ba8932045d7397f32a33726。
- **ResolvedTimeline 只读解析已实现（2026-12-22，协议保持 13）**：新增 contracts/timeline.rs 的 `ResolveTimelineRequest{workspace_id,project_id,actor_id,revision_id?}`、`ResolvedTimelineView{revision_id,total_duration,primary_scene_track{items/placements/gaps},tracks{id,kind,z_order,muted,locked,clips}}`；core `timeline::resolve_timeline` 验证 project workspace、revision 归属与 actor，复用 `Composition::resolve_primary_timeline()`，输出 gaps 与真实 track clips，total_duration 取 primary 与 track end 最大值；HostRequest::ResolveTimeline/service dispatch 已接入。前端新增 timeline-controller（按 projectId:revisionId 缓存、ensure 一次、迟到 epoch 隔离、errorKey、reload、reset）；bridge resolveTimeline；timeline-model 仅 `buildTimelineRowsFromResolved` 格式化 Host 结果，不再本地解 placement/gap；timeline 组件消费 resolvedTimeline；app 以 Host `total_duration` 作为 timeline span，loading/error+retry 占位。\n- ResolvedTimeline 验证：Rust 合约测试 resolved_timeline_projects_primary_gaps_and_track_clips（placements 0–4/6–12s、gap 2s、audio clip 10–14s、total 14s、revision 指定、workspace_mismatch）；Node 全量 **182 passed / 0 failed**（新增 timeline-controller + bridge resolved 映射）；Rust 全量 **383 passed / 2 ignored / 0 failed**。真机首次发现 `max(scene 总和, resolved)` 误用使 span 仍为 10s，已修正只用 Host total；重建后真机时间轴显示 `0.0 秒 / 5.0 秒`，刻度 0.0/1.3/2.5/3.8/5.0s，真实 clip 与未绑定提示正常。最终 zip 25,884,311 字节，SHA-256 a472fdf7b399fae019bfc58504c805029c5f52e6ee6fb76dfd220c37e01a043e；Host 55724 / desktop 22368。
- ResolvedTimeline **可写剪辑/移动/裁切命令仍不在本次范围**（D5 另立项）；本轮仅只读解析与展示。\n- 真实 GUI 多宽度/读屏/两窗口并发等仍未专项完成；本报告不把它们视为通过。