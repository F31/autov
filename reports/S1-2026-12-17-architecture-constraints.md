# S1 证据：架构约束表、状态所有权与契约版本检查

> 日期：2026-12-17（UTC+08:00）  
> 范围：S1 任务 3.6 的私有表访问、状态单主/禁止双写、Revision/Job/Policy 唯一写入、单一权威列、API/SPI/Schema 版本与迁移连续性、OpenSpec 严格校验、文档链接和人工检查点。  
> 结论：已把表所有权、仓库实现隔离、唯一写入、权威列、版本常量、迁移连续性和生产代码越界表访问纳入自动化检查，并在架构 CI 中执行；无法完全自动化的约束登记了负责人、评审日期和证据。任务 3.6 已按本地可验证项勾选；GitHub 托管 runner 未在本机执行。

## 实现

- **约束登记**
  - 新增 [constraint-checks.json](../docs/architecture/constraint-checks.json)，登记：
    - 27 张 schema 表的所有权（3.6 收口时数量；任务 7.8 新增 `job_remote_operations` 后当前为 28 张，见[远程操作对账证据](S1-2026-12-17-remote-operation-reconciliation.md)）；
    - 10 个 Repository 实现的表范围；
    - 7 个 schema/API/SPI 版本常量；
    - Revision、Job、Policy 的唯一写入表；
    - 6 个不应出现在其他组件中的单一权威 JSON 列；
    - 5 个人工检查点及其负责人、评审日期、自动化边界和证据。
- **自动化检查**
  - 新增 [check-constraints.mjs](../tests/architecture/check-constraints.mjs)：
    - 解析 schema 常量、迁移序列、表和列；
    - 解析 SQLite Repository 实现引用的表；
    - 检查 schema 表是否恰好由一个内部所有者或 Repository 拥有；
    - 检查 Repository 是否访问其他所有者的表；
    - 检查 Revision/Job/Policy 的唯一写入；
    - 检查 `composition_json`、`plan_json`、`goal_json`、`grant_json`、`entry_json`、`event_json` 的单一权威表；
    - 检查生产代码在基础设施允许文件之外是否直接引用私有表；
    - 检查版本常量存在且为正数，Schema 版本与迁移 1..N 连续；
    - 检查人工检查点字段完整、负责人和评审日期可追溯。
  - 自检 fixture 覆盖 7 类失败：
    - Repository 访问其他所有者的表；
    - 重复表所有权；
    - Schema 表没有所有者；
    - 权威列重复出现；
    - 迁移版本断档；
    - 人工检查点缺少负责人；
    - 基础设施外生产代码引用私有表。
- **文档链接**
  - 新增 [check-docs.mjs](../tests/architecture/check-docs.mjs)，按 Git 跟踪/未跟踪清单检查相对 Markdown 链接。
  - 已有 OpenSpec strict 步骤继续在架构 CI 中执行。
- **CI 与文档**
  - [architecture workflow](../.github/workflows/architecture.yml) 增加约束自检、约束检查与文档链接检查。
  - README 增加相应约束登记、脚本和 CI 说明。

## 验证

- `node tests/architecture/check-constraints.mjs --self-test`：通过，检测 7 个预期违规 fixture。
- `node tests/architecture/check-constraints.mjs`：通过：
  - 27 张 schema 表（3.6 收口时；当前为 28 张）；
  - 10 个 Repository；
  - 7 个版本面；
  - 5 个人工检查点。
- `node tests/architecture/check-dependencies.mjs --self-test`：通过。
- `node tests/architecture/check-dependencies.mjs`：通过。
- `node experiments/tools/check-boundary.mjs`：通过。
- `node tests/architecture/check-docs.mjs`：通过；**604 links / 0 broken**。
- OpenSpec strict：通过。
- 本轮未修改 Rust 运行时；上一轮完整测试为 **213 passed, 0 failed, 2 ignored**。

## 边界

- 人工检查点登记的是评审义务和责任人，不等于已经完成一次独立人工评审；发布前仍需按登记内容复核。
- 表所有权和单一权威列检查覆盖持久化结构；事务共享、派生视图、Policy 信任边界与跨组件语义仍由人工检查点和现有契约测试共同约束。
- 私有表检查以 schema 表名和 Repository 实现块为边界；基础设施内部仍允许唯一 SQLite 适配器访问全部表，因此不使用“组件直接访问他方私有表”的绕过路径。
- 版本检查验证常量存在、正数、Schema 迁移连续；完整兼容性策略和回滚决策仍须由 ADR 与变更评审确认。
- 本环境没有 GitHub 托管 runner，未声称远程架构 workflow 已运行。
