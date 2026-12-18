# V0.9.6 任务 14.1：当前基线重构与旧版兼容链移除

> 日期：2026-12-18（UTC+08:00）
> 任务：`build-base-v092` 14.1 重构到 V0.9.6 唯一活跃基线，不保留旧版运行时兼容。
> 结论：Composition v1–v6、Component Pack v1–v6、SQLite v1–v14 的运行时读取/迁移链及兼容 fixture 已删除；SQLite 改为单一 `schema_baseline.sql`（版本 15）；RightsRecord 旧布尔字段移除并由 `deny_unknown_fields` 拒绝旧形态；Host API/Worker 协议只接受当前版本。完整 workspace 测试 **340 passed / 0 failed / 2 ignored**，V0.9.6/R4 其余任务未实现，V096-T01～T08 未运行。

## 变更

### Composition

- 删除 `LEGACY_COMPOSITION_SCHEMA_VERSION` 及 v2–v6 常量、`migrate_to_current()`、旧字段夹带校验辅助函数。
- `Composition::validate()` 只接受当前 `COMPOSITION_SCHEMA_VERSION = 7`；旧版本返回 `UnsupportedSchemaVersion`。
- 项目创建与命令批次不再迁移旧 Composition：旧初始快照和旧命令基础直接结构化拒绝。
- 删除 v1–v5 legacy fixture 与 7 个旧迁移/夹带测试，改为当前基线的旧版本拒绝与未来版本拒绝测试；保留当前 Schema 下的 illustration round-trip 测试。
- 旧 Revision 原文只读保留；当前运行时不会把它当作可执行创作事实。

### Component Pack

- 删除 `LEGACY_COMPONENT_PACK_SCHEMA_VERSION` 及 v2–v6 常量与全部按版本分支：模板要求、数据集绑定、Editability、Style/animation intent、illustration 与 IsoStack 只按当前 v7 校验。
- `effective_editability()` 不再从旧模板推导兼容操作；未通过校验的清单不授予任何操作。
- 旧 Pack 版本统一返回 `unsupported_schema_version`；旧版本清单不能通过夹带新字段绕过。
- 删除包合同测试中的 legacy v1–v6 分支，增加 v1–v6 全部拒绝的断言。

### SQLite

- 将 v1–v15 的完整当前 Schema 提取为 [schema_baseline.sql](../storage/autov-infra/src/schema_baseline.sql)；[schema.rs](../storage/autov-infra/src/schema.rs) 只保留 `SCHEMA_VERSION = 15` 与单一 `MIGRATIONS` 基线记录。
- 新数据库由单一基线 DDL 一次创建；已存在的 v15 数据库可继续打开；非 v15 数据库返回 `UnsupportedSchemaVersion`，需一次性离线迁移或只读备份恢复；未来版本仍拒绝。
- 删除 v1–v14 迁移 SQL、contiguous migration 校验与 15 段迁移测试；新增单一基线建表测试（schema_migrations + 28 张业务表）及旧版本拒绝测试。
- 架构约束检查器 `check-constraints.mjs` 增加 `migration_mode: baseline`、外部 baseline SQL 解析、`version: SCHEMA_VERSION` 符号解析与基线单迁移自测；registry 记录 baseline 文件并更新 Schema 兼容策略的人工检查点。

### RightsRecord 与导入

- 删除旧 `commercial_use`/`distribution` 布尔字段；`permits()` 只依据当前 per-use `RightsStatus`，归属用途仍需有效 notice。
- `RightsRecord` 增加 `deny_unknown_fields`；带旧布尔字段的 JSON 被拒绝。
- 更新 source.fetch/local import 的 rights 构造与导入测试断言；不改变“无证据不授予商业/分发/归属权利”的默认策略。

### Host/Worker 协议

- Host API 当前协议 4 与 Worker 协议 4 只接受当前版本；IPC 握手、Worker 请求/响应继续拒绝不匹配协议。
- 新增旧 Host 协议（当前版本−1）握手拒绝断言；未新增任何旧协议回退分支。

### 文档与架构

- 更新 `docs/architecture/constraints.md`、`docs/development/standards.md`、`docs/development/coding-standards.md` 的 Schema 变更政策：当前基线 + 一次性迁移/只读或明确拒绝，不保留逐版本运行时兼容链。
- 更新 ADR02/03/04/05/06/09 与 ADR 索引，记录旧版本运行时不可读、SQLite 单一基线、RightsRecord 清理与任务 14.1 完成证据。
- 更新 OpenSpec Base 任务的 3/5 组历史说明、14.1 勾选与规划计数。

## 验证

| 检查 | 结果 |
|---|---|
| `cargo test --locked --workspace --all-targets -j 1` | **340 passed / 0 failed / 2 ignored** |
| `cargo fmt --all -- --check` | 通过 |
| `cargo clippy --locked --workspace --all-targets -- -D warnings` | 通过 |
| `cargo check --locked --workspace --all-targets` | 通过 |
| 架构依赖/边界/约束检查（含 self-test） | 通过；29 schema tables / 10 repositories / 7 version surfaces |
| Rust 质量审计（含 self-test） | 通过；95 production Rust files |
| 安全扫描与供应链检查 | 通过；504 text files / 95 production Rust files；129 packages |
| OpenSpec `validate --all --strict` | **8/8 passed** |
| 现存 Markdown 链接（忽略索引中已删除的旧设计文档） | 997 links / 0 broken |

完整单命令首次执行曾遇到 Windows `link.exe LNK1104` 无法打开临时测试 exe；按包逐个运行时全部通过，再执行完整命令也通过（340/2）。该现象为当时链接输出锁，不是测试失败。

## 未完成与边界

- 未实现旧数据的一次性离线迁移器；当前策略是运行时拒绝旧版本，历史原文只读保留，后续由用户确认的离线迁移/备份恢复处理。这符合任务 14.1 的“拒绝或只读/离线迁移”验证边界，但不等于已完成历史数据迁移。
- 未新增 V0.9.6/R4 的草稿、候选、命名版本、项目生命周期、视频检查、导出版本绑定或四视图工作台；这些仍由任务 14.2–14.7、15.1–15.6 实现，V096-T01～T08 未运行。
- 新设计文档（V0.9.6、R4 指南、R4 HTML）仍是用户工作区未跟踪文件；本次未将其纳入提交。旧设计文档删除仍为工作区状态。
- 仓库 `tests/architecture/check-docs.mjs` 仍会尝试读取索引中已删除的旧设计 Markdown 而失败；这是用户未提交的设计文档替换造成，需在文档替换提交后重跑。当前新增/修改链接将按现有文件复跑核对。
- 任务 14.1 的重构不改变发布门禁：Base 仍需 B01–B10、R4 约束、M1、§39 blocking 与 V096-T01～T08 的真实桌面/故障注入/DB 快照证据。
