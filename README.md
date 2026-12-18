# autov

本地优先的多场景动画视频创作工具。当前设计基线是 [V0.9.6 完整技术设计方案](docs/映序_V0.9.6_完整技术设计方案.md)，交互基线为 [R4 UI/UE 设计及开发指南](docs/映序_V0.9.5_UI-UE设计及开发指南_R4.md)；范围以 §30、验收以 §39.3 为准。工程约束见 [技术架构约束](docs/architecture/constraints.md)、[开发规范](docs/development/standards.md) 与 [编码质量标准](docs/development/coding-standards.md)。

当前状态：S0 的 G01/G02/G03/G06/GLink 已有实验证据；G05 与 Agent Runtime PoC（任务 1.8）仍作为 Base 后续缺口。已按用户批准的 M0 核心范围建立生产 Rust 工作区，并跑通一个真实 Core Host → Revision 命令 → Plan/Job → rust-skia 渲染 → FFmpeg 编码/M0 探测的垂直切片。**这是 M0 核心技术预览，不是完整 Base 发布**；S0.5/S1 任务勾选仍在收口。详见 [M0 核心切片证据报告](reports/M0-2026-12-16-runnable-core-slice.md)。

架构边界由 [component-registry.json](docs/architecture/component-registry.json) 登记，依赖、循环、反向依赖与实验隔离检查由 [check-dependencies.mjs](tests/architecture/check-dependencies.mjs) 执行，并已配置 [architecture CI](.github/workflows/architecture.yml)。本地等价命令见下方“构建与检查”。

表所有权、唯一写入、单一权威列、版本与迁移连续性由 [constraint-checks.json](docs/architecture/constraint-checks.json) 和 [check-constraints.mjs](tests/architecture/check-constraints.mjs) 约束；无法完全自动化的条款登记为带负责人和评审日期的人工检查点。相对文档链接由 [check-docs.mjs](tests/architecture/check-docs.mjs) 校验。

## 工作区

- `contracts/autov-contracts`：纯领域、协议、精确时间、Composition IR、Plan/Job/Policy 与 Ports。
- `kernel/autov-kernel`：单写 Host 锁/epoch、工作区 `.autov` 状态目录约束与用户私有 IPC。
- `components/autov-core`：Project/Revision 用例、纯命令、编译器、Plan/Job、任务执行。
- `storage/autov-infra`：SQLite UoW/仓储、受管 Blob、发布 journal、恢复、隔离与离线备份。
- `providers/autov-providers`：rust-skia 二维渲染器、FFmpeg 探测/编码 Provider。
- `apps/autov-app`：Core Host、CLI 与独立 `autov-worker` 进程（测试 fixture 位于 `tests/fixtures`）。
- `tests/architecture`：生产工作区依赖边界检查。

## 构建与检查

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
# 需先安装 cargo install --locked cargo-audit --version 0.23.0
cargo audit --deny warnings
node tests/architecture/check-dependencies.mjs
node tests/architecture/check-constraints.mjs
node tests/architecture/check-docs.mjs
node tests/quality/check-rust-quality.mjs
node tests/security/check-supply-chain.mjs
node tests/security/check-security.mjs
node experiments/tools/check-boundary.mjs
npx -y @fission-ai/openspec@2.4.1 validate --all --strict
```

真实媒体测试需要设置 `AUTOV_FFMPEG` / `AUTOV_FFPROBE`（FFmpeg 构建需提供已批准的 `libopenh264`），渲染测试需要可用的 Noto Sans SC 字体；未设置时相关测试会显式报告 `not_run`。

Rust 质量门禁由 [quality workflow](.github/workflows/quality.yml) 执行，固定工具链与 `Cargo.lock`，禁止全局 `allow`，并要求生产路径的 `unwrap`/`expect`/`panic`、`unsafe` 安全注释和资源释放符合 [质量例外登记](docs/development/quality-exceptions.json)。

供应链与安全检查由 [security workflow](.github/workflows/security.yml) 执行：固定 cargo-audit 0.23.0 审计 RustSec 漏洞，按 [供应链策略](docs/security/supply-chain-policy.json) 检查许可证并核对 [CycloneDX SBOM](reports/sbom.cdx.json)，同时扫描密钥、敏感地址、调试残留与外部进程参数化。

## 离线备份与恢复

```powershell
# 先停止 Core Host；备份工具会取得单写 Host 锁
.\target\debug\autov-backup.exe backup --workspace C:\path\to\workspace --target C:\path\to\backup
# 恢复到新的工作区；目标 .autov 目录不能已存在
.\target\debug\autov-backup.exe restore --backup C:\path\to\backup --workspace C:\path\to\new-workspace
```

备份包含一致的 SQLite 快照、受管 Blob 清单与全部已提交 Blob；恢复会先校验数据库哈希和 Blob 清单，发现缺失或损坏时拒绝写入，并保留备份中仍可恢复的其他对象。

远程调用超时进入 `reconciling` 后，可用离线对账工具查看并确认结果：

```powershell
# 先停止 Core Host
.\target\debug\autov-reconcile.exe list --workspace C:\path\to\workspace
# retry：确认远端未执行并重新排队；fail：确认失败并关闭 Job
.\target\debug\autov-reconcile.exe resolve --workspace C:\path\to\workspace --operation <operation-id> --resolution retry
```

未知远程操作未确认前不会自动重试；未知预算保持 `unknown`，不会提前释放。

## M0 演示

```powershell
# 1. 启动单写 Core Host（不监听 TCP）
$env:AUTOV_FFMPEG = "C:\path\to\ffmpeg.exe"
$env:AUTOV_FFPROBE = "C:\path\to\ffprobe.exe"
$env:AUTOV_WORKER = "C:\path\to\autov-worker.exe" # 或放在 autov-core-host 同目录
.\target\debug\autov-core-host.exe --workspace C:\path\to\workspace

# 2. 另一个终端创建项目、应用命令、渲染
$env:AUTOV_NO_AUTOSTART = "1"
.\target\debug\autov.exe --workspace C:\path\to\workspace project create --name "M0 Demo" --id project-demo --actor demo
.\target\debug\autov.exe --workspace C:\path\to\workspace apply --project project-demo --commands examples/m0-demo-commands.json --actor demo
.\target\debug\autov.exe --workspace C:\path\to\workspace render --project project-demo --font "Noto Sans SC=C:/Windows/Fonts/NotoSansSC-VF.ttf" --actor demo
```

`render` 输出的 `artifact.path` 是工作区 `.autov/blobs/` 中的内容寻址 MP4 文件；当前版本尚未提供带授权的对外导出命令。

Plan 启动支持显式类型化入口：`autov start --plan <id>` 兼容通用启动；`start-preparation --plan <id>` 与 `start-production --plan <id>` 会先校验 Plan body 类型，再走共享的单事务授权/预算/Job/Outbox/幂等路径。类型不匹配直接结构化失败，不消耗 Grant 或预算。

生产 Job 完成后，`autov acceptance create <job-id>` 生成 AcceptanceReport，`autov acceptance get <job-id>` 查询报告。Job 技术成功只将报告推进到 `ready_for_review`；只有受控 `autov-approve acceptance-review` 在交互确认后可记录 `accept`/`reject`，报告绑定 Goal/Revision/Plan/Job 与产物证据，新 Revision 不继承旧报告。

```powershell
.\target\debug\autov.exe --workspace C:\path\to\workspace acceptance create job-...
.\target\debug\autov-approve.exe --workspace C:\path\to\workspace acceptance-review --job job-... --actor reviewer --decision accept --note "checked"
```

已 accepted 的产物可经可信渠道导出到外部目录：`autov-approve export --job <job-id> --artifact <artifact-id> --target <absolute-path> --actor <actor> [--overwrite]`。导出先写目标目录临时文件并校验 hash/长度，再原子替换；目标位于 `.autov` 受管区域会被拒绝，覆盖已有文件必须显式传入 `--overwrite` 并交互确认。`autov exports <job-id>` 查询脱敏后的 ExportReceipt；外部目录不进入 Blob/Content 权威状态。

Plan 观察不改变计划身份：`autov plan estimate <plan-id>` 追加静态 PlanEstimate，`autov plan estimates <plan-id>` 查看历史；`autov plan route <plan-id>` 生成 RouteDecision 并列出当前能力快照中的缺失 Provider/能力，`autov plan routes <plan-id>` 查看历史诊断，`autov plan approvals <plan-id>` 查看关联必需动作与当前 Grant/policy epoch 的 ApprovalSnapshot。StartJob 仍以 Grant 的实时校验为准，过期或 Plan 不匹配的 Grant 不能启动 Job。

能力注册表：`autov capabilities` 查询当前声明的能力与已安装 Provider 的交集健康状态；`autov-approve probe-capabilities` 经可信渠道探测并持久化带 hash 的快照；`autov capability-snapshots` 查看已持久化快照。未安装 Provider 显示为 `not_installed`，持有活动 Lease 的能力显示为 `busy`，未知能力不会标记为支持。

Core Host 通过独立 `autov-worker` 子进程执行渲染与媒体节点；部署时需同时提供 Worker 可执行文件，或设置 `AUTOV_WORKER`。外部副作用审批还需要与 Host 同目录的 `autov-approve` 可执行文件。

Worker 按 Plan 的 `ResourceLimits` 应用内存/CPU/活跃进程边界；staging 磁盘上限由 Host 巡检强制，Worker 请求/响应/日志均有大小上限。

Worker 在节点执行期间向 Host 发送心跳；Host 仅在最近 Worker 心跳新鲜时续租，陈旧心跳停止续租但仍由现有超时/取消/恢复路径处理。

Host 会复用资源限制匹配的空闲 Worker 会话；每个任务仍有独立心跳、超时/取消与结果校验，进程退出、协议错误或池关闭时销毁相应会话。

外部副作用计划需要 `ApprovalGrant`。仅与 Core Host 同目录的受控 `autov-approve` 可在交互终端中签发/撤销计划绑定授权；普通 IPC、CLI 非交互/MCP 路径不能签发。

Policy epoch 按工作区持久化并随 Grant 绑定；`autov policy epoch` 可查询当前值，受控 `autov-approve advance-epoch --expected <current>` 可在交互确认后推进 epoch。推进后旧 epoch Grant 不能启动新 Job，已有 Job、预算与历史记录保留。

```powershell
.\target\debug\autov.exe --workspace C:\path\to\workspace policy epoch
.\target\debug\autov-approve.exe --workspace C:\path\to\workspace advance-epoch --expected 1
```

Core Host 装配生产直链 `source.fetch` Provider，并支持授权直链导入的工作区 OperationPlan、Job 执行与 SourceAsset/Original Representation/RightsRecord/ImportReport 登记：只接受 PublicOnly 公网目的地，逐跳解析并绑定已验证 IP，限制重定向与响应体，失败/取消/超限不登记 ready 资产。目的和访问/使用权确认只由同目录受控 `autov-approve` 的交互终端入口提交；普通 IPC/MCP 路径不能创建导入计划或签发 Network grant。真实公网链路已使用 `httpbin.org` 公共测试文件完成一次验收，长期回归仍以隔离夹具为主。

领域事件使用统一 EventEnvelope 与事务 outbox，投递消费按 `(event_id, consumer)` 去重。Host API `ReadEvents` 支持增量游标分页；未提供游标或游标对应事件已不可用时返回 `snapshot_required` 与最新游标，客户端须读取完整状态快照后再继续。事件信封只接受受长度限制的 `payload_ref` 引用，拒绝内联 `data:`/base64 大媒体，不把凭据或媒体本体放进事件。

Content Hub 核心模型以 `AssetKind` 区分 SourceAsset/MediaAsset/DatasetAsset，Representation 区分 Original、Mezzanine、Proxy、Thumbnail、Delivery，并持久登记 AssetUsage 与血缘关系。`autov asset list` / `autov asset get <asset-id>` 可读取资产、表示、使用与血缘；`apply` 支持 `set_layer_asset` 显式 rebind，旧 Revision 保持原资产，新 Revision 记录使用与替换关系。生产计划要求图像素材具有匹配的 Original 或 Mezzanine 表示；Proxy/Thumbnail 不能冒充正式生产输入。

本地文件导入通过受控 `autov-approve import-file` 创建 workspace OperationPlan，并使用与直链导入相同的 Import Job 执行器；它不创建项目、Revision、分析或生产 Job。当前支持 PNG/JPEG、MP4/H.264、WAV/MP3、SRT/VTT；图片生成 Thumbnail，H.264 MP4 生成 Proxy 与 Thumbnail，音频/字幕只登记 Original。CSV/JSON 可通过 `--dataset-spec <schema.json>` 进行带列类型、稳定键、单位、预期行数校验的类型化数据导入，成功时登记 DatasetAsset（规范 JSON 快照）；缺失/重复键、单位不一致或 NaN 等以结构化诊断失败，不静默丢弃异常行。ImportSession 记录 Running/Ready/Failed/Cancelled，损坏、超限或无法探测的文件不登记 ready 资产、表示或 ImportReport。

授权直链导入的基本流程（Base CLI）：

```powershell
.\target\debug\autov-approve.exe --workspace C:\path\to\workspace import-url --url "https://example.com/file.mp4" --purpose import_for_editing --max-bytes 104857600 --declarant "local-user"
.\target\debug\autov-approve.exe --workspace C:\path\to\workspace grant --plan <plan-id> --grant-id <grant-id> --actor cli --action network
.\target\debug\autov.exe --workspace C:\path\to\workspace start --plan <plan-id> --grant-id <grant-id> --actor cli --key my-import
.\target\debug\autov.exe --workspace C:\path\to\workspace import report <job-id>
```

导入计划的用途、访问/使用权利确认和 Network 授权分别保存；商用、分发与署名权利不因用户确认访问/使用而自动提升。当前 UI 入口为受控 CLI；桌面 UI 仍属后续验证。

本地文件导入的基本流程：

```powershell
.\target\debug\autov-approve.exe --workspace C:\path\to\workspace import-file --path C:\media\clip.mp4 --purpose import_for_editing --max-bytes 104857600 --declarant "local-user"
.\target\debug\autov.exe --workspace C:\path\to\workspace start --plan <plan-id> --actor cli --key local-import
.\target\debug\autov.exe --workspace C:\path\to\workspace import session <job-id>
.\target\debug\autov.exe --workspace C:\path\to\workspace import report <job-id>
```

CSV/JSON 数据导入示例：

```powershell
.\target\debug\autov-approve.exe --workspace C:\path\to\workspace import-file --path C:\media\inventory.csv --dataset-spec C:\media\inventory.schema.json --purpose import_for_editing --max-bytes 104857600 --declarant "local-user"
```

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

RightsRecord 按用途保守检查：访问与使用分别要求对应状态已声明或已验证；商用与分发还需要对应状态成立且传统布尔字段为 true；署名用途要求署名状态成立且提供非空署名文本。unknown/rejected 不会被自动提升为可用权利。

内容 GC 使用显式预览与预览哈希绑定执行：原件、活动 Job、未过期计划、历史 Revision、用户锁定资产与已交付 Artifact 为根；只有无根引用的 Artifact、表示和 Blob 进入候选。用户锁与已交付物是受控保留根，登记/移除与 GC 执行只接受可信 `autov-approve` 渠道。

```powershell
.\target\debug\autov.exe --workspace C:\path\to\workspace content gc-preview
.\target\debug\autov.exe --workspace C:\path\to\workspace content retention
.\target\debug\autov-approve.exe --workspace C:\path\to\workspace content-protect --target asset --id <asset-id> --kind user-lock --reason "keep original" --actor local-user
.\target\debug\autov-approve.exe --workspace C:\path\to\workspace content-gc --preview <preview-hash>
```

知识条目通过受控 JSON knowledge pack 登记，并记录来源、权利引用、版本、定位、适用域与状态。固定中文术语、标签、关键词与直接引用可检索；工作区条目对所有项目可见，项目条目仅在所属项目可见，撤销或过期条目不进入有效结果。

```powershell
.\target\debug\autov-approve.exe --workspace C:\path\to\workspace knowledge-register --path C:\knowledge\handbook.pack.json --declarant "local-user"
.\target\debug\autov.exe --workspace C:\path\to\workspace knowledge search --query "缓存"
.\target\debug\autov.exe --workspace C:\path\to\workspace knowledge get k_cache_001
.\target\debug\autov.exe --workspace C:\path\to\workspace knowledge rebuild-index
.\target\debug\autov-approve.exe --workspace C:\path\to\workspace knowledge-revoke --id k_cache_001
```

Knowledge pack 示例：

```json
{
  "source_ref": "internal-handbook-2026",
  "rights_ref": "user-confirmed-local-doc",
  "entries": [
    {
      "knowledge_id": "k_cache_001",
      "kind": "domain_fact",
      "locator": "第3页 §缓存",
      "title": "缓存命中与版本",
      "body": "缓存键必须包含版本信息。",
      "tags": ["cache"],
      "keywords": ["缓存", "版本"],
      "version": 1
    }
  ]
}
```
