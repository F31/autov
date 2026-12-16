# S1 证据：CSV/JSON 类型化数据导入

> 日期：2026-12-16（UTC+08:00）  
> 范围：S1 任务 4.5 的 CSV/JSON 类型探测、Schema/行数/来源校验、稳定键与缺失/重复/单位/NaN 诊断，以及数据快照登记。  
> 结论：本地 CSV/JSON 可在受控 `import-file --dataset-spec <schema.json>` 路径下完成类型化导入；成功时登记 DatasetAsset（规范 JSON 快照）与包含 DatasetReport 的 ImportReport，异常行以包含行号/列名的结构化诊断整体失败，不静默丢弃。任务 4.5 已按现有验证项勾选；后续任务 4.6/4.7 已分别补齐 Rights/GC 与 KnowledgeEntry；4.3 不因此视为完成。

## 实现

- **数据契约**
  - [content.rs](../contracts/autov-contracts/src/content.rs) 增加 `AssetKind::DatasetAsset`、`DatasetValueKind`、`DatasetColumnSpec`、`DatasetImportSpec`、`DatasetDiagnosticCode`、`DatasetDiagnostic`、`DatasetReport` 与 `DatasetSnapshot`。
  - Schema 规格要求非空 source、非空 key、至少一列、列名唯一、单位只用于数值列，且稳定键必须是已声明的 string 列。
  - `LocalImportRequest` 增加可选 `dataset` 规格；`LocalImportResult` 增加 `asset_kind` 与 `dataset_report`；`ImportReport` 增加 `dataset_report`，并保持直链/媒体导入向后兼容。
- **本地数据解析与诊断**
  - [local_import.rs](../providers/autov-providers/src/local_import.rs) 在原始文件通过流式 SHA-256/长度与 Plan 指纹校验后进入数据集分支。
  - 内容以 `[`/`{` 或 `.json` 判定 JSON，其他按 CSV；CSV 解析支持 BOM、引号、转义引号、CRLF/LF 与引号内换行。
  - 按 Schema 做字符串/数值/布尔类型校验，支持数值单位后缀（例如 `12.5ms`）与单位一致性诊断；拒绝 NaN/Infinity。
  - 校验缺失/额外列、行字段数、预期行数、稳定键缺失与重复；所有问题形成带行号/列名的 `DatasetDiagnostic`。
  - 任何诊断都会使导入失败，并将诊断列表放入结构化错误 details；不写入 Snapshot/Asset/ImportReport，异常行不被静默删除或伪装为成功快照。
  - 合法数据写入规范 JSON 数据快照 `data-snapshot.json`，其中包含 Schema、行数、源标签、源哈希与类型化行；数据 Asset 使用该快照的内容哈希与字节数，类型为 `DatasetAsset`。
  - 快照只保留规范化数据；原始 CSV/JSON 源文件不另存为 SourceAsset，来源由文件名、源哈希与 DatasetReport 记录。
- **Job / Host / CLI**
  - [job.rs](../components/autov-core/src/job.rs) 本地导入节点登记 DatasetAsset、Original Representation、ImportReport（含 DatasetReport）与 ImportSession；数据导入不产生 Preview Artifact，也不创建项目、Revision、分析或生产 Job。
  - [autov-approve.rs](../apps/autov-app/src/bin/autov-approve.rs) 的 `import-file` 新增 `--dataset-spec <schema.json>`，读取并校验 Schema 后嵌入受控 Plan；[service.rs](../apps/autov-app/src/service.rs) 只允许受控入口创建计划。
  - 数据导入同样无需 Network/ApprovalGrant，可直接通过 `autov start --plan <id>` 执行；`autov import report`/`import session` 可读取结果。

`inventory.schema.json` 示例：

```json
{
  "source": "warehouse-export",
  "key": "product_id",
  "expected_rows": 2,
  "columns": [
    { "name": "product_id", "kind": "string" },
    { "name": "price", "kind": "number", "unit": "CNY" },
    { "name": "active", "kind": "boolean" }
  ]
}
```

## 验证

- `cargo test --workspace`（真实 FFmpeg/font 环境，`CARGO_BUILD_JOBS=1`）：**172 passed, 0 failed, 2 ignored**；ignored 为 opt-in 公网测试。
- Provider 测试（[local_import.rs](../providers/autov-providers/tests/local_import.rs)，11 项）新增覆盖：
  - 合法 CSV，按 Schema 生成类型化 DatasetAsset 快照与 DatasetReport；
  - 合法 JSON（含 `rows` 包装与数值单位字符串）；
  - 缺失键、重复键、NaN、单位不一致、非法类型同时报告为结构化诊断；
  - 预期行数不一致诊断；
  - 带逗号、转义引号和引号内换行的 CSV 标签正确保留。
- HostService 集成测试（[import_contract.rs](../apps/autov-app/tests/import_contract.rs)）：
  - CSV 数据导入成功：读取 DatasetAsset、Original Representation、DatasetSnapshot、ImportReport/DatasetReport、ImportSession；无 Preview Artifact、无项目；
  - 含 NaN 的数据导入失败：ImportSession Failed、无 Asset/ImportReport，错误摘要包含 dataset diagnostics；
  - 数据集 Plan 仍由受控入口创建，无 Grant 启动。
- 契约测试（[content_contract.rs](../contracts/autov-contracts/tests/content_contract.rs)）：
  - DatasetAsset 种类序列化；
  - Schema 要求已声明 string 稳定键，未知键/数值键被拒绝。
- 其他检查：
  - `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`：通过；
  - OpenSpec strict 8/8；架构依赖检查 6 package；实验边界检查通过；Markdown 链接 410 links / 0 broken；`git diff --check` 通过。
- 证据状态：本地数据集导入不依赖公网；两个 ignored 公网源测试保持手动 opt-in。

## 未完成 / 边界

- 当前采用显式 `DatasetImportSpec`，不做无 Schema 的自动类型推断；需要用户提供并确认列类型、稳定键、来源标签与可选预期行数。
- CSV/JSON 仅支持当前小型类型化子集：string/number/boolean、扁平对象行、CSV 引号与换行；不支持日期/时间、嵌套对象/数组、任意 JSONPath 映射、单位换算或缺失值的自动补全。
- CSV 数值通过 f64 归一化；JSON 数值保留原始 JSON Number。稳定键必须为 string 列且每行唯一，因此不支持复合键。
- 校验采用严格全量失败策略：任何异常都会返回诊断并使 ImportSession Failed；不生成部分成功快照，也不单独持久化失败报告（诊断在 Provider error details、Job attempt error 与会话错误摘要中）。
- 原始 CSV/JSON 源文件不另行登记为 SourceAsset；若后续需要不可变原件保留，可在保留/GC 任务中扩展。
- PPTX/PDF（4.3）仍未完成；Rights/GC（4.6）与 KnowledgeEntry（4.7）已由后续任务补齐；Worker 隔离、SmartCut/媒体增强等保持未运行。
