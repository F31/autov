# S1 证据：本地文件导入与 ImportSession

> 日期：2026-12-16（UTC+08:00）  
> 范围：S1 任务 4.2 的 ImportSession/ImportReport、本地文件 Import OperationPlan/Job、流式哈希、类型探测、必要 Proxy/Thumbnail、安全检查与格式支持报告。  
> 结论：本地文件可通过受控 `autov-approve import-file` 创建 workspace OperationPlan，并由同一 Import Job 执行器完成导入；导入登记 SourceAsset、Original/必要预览、RightsRecord、ImportReport 与 ImportSession，不创建项目、Revision、分析或生产 Job。任务 4.2 已按现有验证项勾选；后续任务 4.5 补齐 CSV/JSON 数据导入；后续任务 4.6/4.7 分别补齐 Rights/GC 与 KnowledgeEntry；4.3 不因此视为完成。

## 实现

- **导入契约与模型**
  - [capability.rs](../contracts/autov-contracts/src/capability.rs) 新增 `LocalImportRequest`、`LocalImportResult` 与 `ImportDerivative`，并把 `LocalImport` 作为新的 Plan 节点参数和 `content.import` 能力。
  - [content.rs](../contracts/autov-contracts/src/content.rs) 扩展 `ImportReport` 的 `source_kind`、`source_name` 与 `format_report`；新增 `ImportFormatReport`、`ImportSession` 与 `ImportSessionState`（Running/Ready/Failed/Cancelled）；`ArtifactKind` 增加 Proxy。
  - 本地导入仍要求访问/使用权利确认、声明者和取得时间；商用、分发、署名权利保持未知，不因本地选择自动提升。
- **持久化与迁移**
  - [schema.rs](../storage/autov-infra/src/schema.rs) 升级到 Schema v6，新增 `content_import_sessions`；v5→v6 迁移已通过测试。
  - [repositories.rs](../storage/autov-infra/src/sqlite/repositories.rs) 新增 ImportSession 的写入、读取与按 Job 查询最新尝试。
  - 导入 Job 在尝试开始时登记 Running session；成功时推进到 Ready 并关联 Asset 元数据；Provider 失败或取消时推进到 Failed/Cancelled，不留下 ready 资产。
- **本地 Provider**
  - [local_import.rs](../providers/autov-providers/src/local_import.rs) 实现 `LocalFileImportProvider`：
    - 将源文件以 64 KiB 分块复制到受控 staging，同时计算 SHA-256；超过 `max_bytes` 时停止；
    - 校验源文件哈希/长度与 Plan 中固定指纹一致，防止计划后被替换；
    - 通过字节签名识别 PNG/JPEG、MP4、WAV/MP3、SRT/VTT；
    - PNG/JPEG 使用 Skia 解码并生成 Thumbnail；H.264 MP4 使用 FFprobe 校验、FFmpeg 生成 Proxy 与 Thumbnail；WAV/MP3 使用 FFprobe 校验；字幕校验 UTF-8/基本格式；
    - 输出只写入 attempt staging，失败清理由 Job staging 清理路径负责。
  - [autov-core-host.rs](../apps/autov-app/src/bin/autov-core-host.rs) 装配本地导入 Provider。
- **Job / Plan**
  - [compiler.rs](../components/autov-core/src/compiler.rs) 新增本地导入 OperationPlan：Workspace scope、Import、LocalCompute/LocalFileWrite、无 Network 目的地与无强制 grant。
  - [job.rs](../components/autov-core/src/job.rs) 执行本地导入节点，校验 staging 路径未逃逸，提交 Original 与预览 Blob，登记 Asset/Representation/Artifact/ImportReport/ImportSession；JobResult 暴露预览 Artifact。
- **受控入口与查询 API**
  - [api.rs](../contracts/autov-contracts/src/api.rs) 新增 `CreateLocalImportPlan` 与 `GetImportSession`；Host 只信任受控 `autov-approve`。
  - [autov-approve.rs](../apps/autov-app/src/bin/autov-approve.rs) 新增 `import-file`，需交互终端与 `CONFIRM`；[autov.rs](../apps/autov-app/src/bin/autov.rs) 增加 `import session <job-id>`。
  - 本地导入 Plan 无需 Grant；`autov start --plan <id>` 即可启动。普通 IPC/MCP 不能创建本地导入计划。
  - ImportReport 的 `source_name` 只保存文件名，Planned source 路径留在受控本地 Plan 中。

## 验证

- `cargo test --workspace`（真实 FFmpeg/font 环境，`CARGO_BUILD_JOBS=1`）：**164 passed, 0 failed, 2 ignored**；ignored 为 opt-in 公网测试。
- 本地导入 Provider 测试（[local_import.rs](../providers/autov-providers/tests/local_import.rs)，6 项）：
  - PNG 解码、流式哈希、Thumbnail 与格式报告；
  - 流式超过大小上限拒绝且不产生结果；
  - 计划后源文件变化按指纹拒绝；
  - 生成的真实 H.264 MP4 生成 Proxy + Thumbnail（真实 FFmpeg 环境）；
  - 带 AAC 音轨的 H.264 MP4 生成含音轨的 Proxy；
  - WAV 经 FFprobe 校验且无多余预览。
- HostService 集成测试（[import_contract.rs](../apps/autov-app/tests/import_contract.rs)）：
  - 本地导入仅允许受控渠道创建 Plan；无 Grant 启动 workspace Import Job；
  - 成功后登记 SourceAsset、Original/Thumbnail Representation、Thumbnail Artifact、ImportReport 与 Ready ImportSession，字段可经 `GetAsset`/`GetImportSession`/`GetJobResult` 读取；
  - 损坏 PNG：Job Failed，ImportSession Failed，无 Asset/Representation/ImportReport；
  - 超出大小上限：在 Plan 创建前以结构化 `ValidationFailed` 拒绝。
  - 直链导入也登记 ImportSession，失败时记录 Failed；直链报告不生成 Proxy/Thumbnail。
- 其他：
  - 受控 CLI `import-file` 非 TTY 被拒绝；
  - Schema v6 迁移与 ImportSession 存储往返/最新尝试查询测试；
  - v4→v5、v5→v6 迁移测试；
  - Host API 请求/响应 round-trip；
  - `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets -- -D warnings`：通过；
  - OpenSpec strict 8/8；架构依赖检查 6 package；实验边界检查通过；Markdown 链接 399 links / 0 broken；`git diff --check` 通过。

## 未完成 / 边界

- 当前本地导入支持 Base 媒体子集：PNG/JPEG、MP4/H.264、WAV/MP3、SRT/VTT；CSV/JSON 类型化数据导入已由任务 4.5 补充，见 [数据导入证据](S1-2026-12-16-data-import.md)；PPTX/PDF（4.3）仍属后续任务。
- Proxy/Thumbnail 生成当前在 Host 侧 Provider 中运行，尚未接入独立 Worker 进程隔离/提交协议（7.7/7.8）；恢复覆盖与 Worker 崩溃矩阵不在本任务验证范围。
- 格式支持报告只在成功导入时写入 ImportReport；损坏、超限或不支持格式以失败 ImportSession 与 Job 错误记录，不生成成功报告。
- 当前只生成图像 Thumbnail、视频 Proxy/Thumbnail；音频/字幕没有预览表示。视频/音频校验需要 FFprobe，视频 Proxy 需要 FFmpeg 与 libopenh264；工具不可用时明确失败，不伪造表示。
- 导入进度、MediaAsset 派生采用与导入期间的完整 Rights/GC 协调仍属后续任务；GC 预览/执行本身已由任务 4.6 补齐。
