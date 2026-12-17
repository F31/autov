# S1 证据：V0.9.3 设计审视与 OpenSpec 基线更新

> 日期：2026-12-17（UTC+08:00）  
> 范围：对比 V0.9.2 与 V0.9.3 完整技术设计方案，结合当前生产 Rust 实现审视优化项，并更新 OpenSpec 基线、规格与任务。  
> 结论：V0.9.3 只收敛现有组件内部接口与轻量生产，不新增架构层、数据库、执行器、默认引擎或 Base/D304 范围。OpenSpec 已切换到 V0.9.3 基线；Base 新增 V093-C01–C04 任务，Technical 3D 新增 MG01/Sculta 条件任务与许可纪律；DG01 明确排除程序化几何。所有新增任务保持未勾选，未把设计更新当作实现完成。

## 1. V0.9.3 相对 V0.9.2 的优化

- **V093-C01：有限语义目标寻址与稳定引用**：复用现有对象 ID、组件 stable_subobject_ids、ModelManifest part_id/anchor_id 与已声明 Slot/Group/Role；不新增 CSS/XPath、模糊自动命中、独立标签数据库或 Semantic Engine。
- **V093-C02：三级渐进说明与紧凑真实反馈**：L0 目录、L1 审核摘要、L2 完整调用合同；观察复用 Job/ExecutionRecord/IssueRecord/报告投影，不新增 Observation 服务、日志副本或第二状态机。
- **V093-C03：目标驱动审核 recipe 与必要前置复用**：只在固定 M1 recipe 内共享同权限、输入 hash、参数、实现版本与合同的纯计算前置；副作用不合并，缓存不改变承诺图/Plan hash。
- **V093-C04：完整安装/运行资源口径与候选减法**：区分压缩包、实际安装、增量 Pack、模型/额外运行时、下载量与全进程树资源，不以单个二进制大小代表整套系统。
- **V093-C05：建模、动画、渲染分责与条件 MG01**：MG01 仅是 D 的可选 P1 子能力，服务于 D304 已证实无法满足的有限几何缺口，不进入 Base/D304 默认依赖。
- **V093-C06：候选许可与关联项目纪律**：Sculta 及 Jolteon/BoneDry/Hullyeah 等项目分别核验版本、许可证、SBOM、商业分发和资产权利；GPL 或商业分发未明确时只借鉴思想、独立实现或舍弃。

新增验收：**V093-T01**（Base，语义寻址）、**V093-T02**（Base，渐进说明与紧凑真实反馈）、**V093-T03**（MG 条件，拟发布 MG01 时适用）。V093-T01/T02 已纳入 Base §39.3 blocking 清单；V093-T03 不构成 Base/D 门禁。

## 2. 与当前代码实现的对照

当前代码基线（提交 `b1ded8c`）已经具备 V0.9.3 直接复用的基础：

- 单写 Host、OS 锁、用户私有 IPC、workspace/协议/epoch 握手：[host.rs](../kernel/autov-kernel/src/host.rs)、[ipc.rs](../kernel/autov-kernel/src/ipc.rs)；
- UoW、typed Repository、Schema v14 与内容/Blob 恢复：[schema.rs](../storage/autov-infra/src/schema.rs)、[repositories.rs](../storage/autov-infra/src/sqlite/repositories.rs)；
- 类型化 Plan、canonical hash、CapabilityRegistry、Job/Lease/恢复、Policy 与远程对账：[plan.rs](../components/autov-core/src/plan.rs)、[job.rs](../components/autov-core/src/job.rs)、[policy.rs](../components/autov-core/src/policy.rs)；
- 结构化错误/报告、CLI Host 代理、内容导入、验收与外部导出：[api.rs](../contracts/autov-contracts/src/api.rs)、[host_connect.rs](../apps/autov-app/src/host_connect.rs)、[content_management](../openspec/changes/build-base-v092/specs/content-management/spec.md)、[delivery_quality](../openspec/changes/build-base-v092/specs/delivery-quality/spec.md)。

尚未实现、因此新增或修订任务的部分：

- 没有语义键查询与解析到具体 ID 的生产合同，也没有模型/Pack 换版映射缺口的 Base 验收流程；对应 Base 任务 **13.1**。
- 已有能力快照、结构化错误和多种报告，但没有 L0/L1/L2 三级说明和 actor/scope 紧凑观察投影；对应 **13.2**。
- 当前 Plan/Compiler 是最小固定线性执行路径，尚未实现 M1 审核 recipe 注册表和必要前置复用；对应 **13.3**。
- 已有 ResourceLimits、SBOM/安全 CI 与验收证据，但没有完整安装/进程树资源口径；对应 **13.4**。
- 没有 Technical 3D、MG01 或 Sculta 集成；Technical 3D change 增加 2.5 与 7.1–7.3 条件任务，不阻塞 Base 或 D304。

## 3. OpenSpec 更新

- [config.yaml](../openspec/config.yaml)：唯一设计来源改为 V0.9.3；说明 V0.9.3 继承 V0.9.2 架构与 ADR，不新增平台层；保留历史 `*-v092` 目录名说明。
- [openspec/README.md](../openspec/README.md)：更新当前状态为 Base 已有实现与 37/94 任务证据，记录 93 条 Requirement、190 个 Scenario、188 个任务，并加入 V093-C01–C06 映射。
- Base [proposal.md](../openspec/changes/build-base-v092/proposal.md) 与 [design.md](../openspec/changes/build-base-v092/design.md)：更新 V0.9.3 基线、当前实现证据与 V0.9.3 收敛决策 D10。
- Base 规格：
  - [composition-authoring](../openspec/changes/build-base-v092/specs/composition-authoring/spec.md)：新增有限语义目标寻址；
  - [agent-knowledge](../openspec/changes/build-base-v092/specs/agent-knowledge/spec.md)：新增三级渐进能力说明、紧凑结构化观察与 target-driven M1 场景；
  - [planning-execution](../openspec/changes/build-base-v092/specs/planning-execution/spec.md)：新增审核 recipe 必要前置复用；
  - [interfaces-distribution](../openspec/changes/build-base-v092/specs/interfaces-distribution/spec.md)：增加 MCP 稳定高层目录与内部实现非一一对应约束；
  - [delivery-quality](../openspec/changes/build-base-v092/specs/delivery-quality/spec.md)：新增完整安装/运行资源口径。
- Base 任务：新增 13.1–13.4；修订 8.4、10.2、10.3、12.5 以纳入 V0.9.3 要求。Base 任务数 94，已勾选 37，新增项全部未勾选。
- Technical 3D：
  - [spec.md](../openspec/changes/add-technical-3d-v092/specs/technical-3d/spec.md)：增加候选预筛只替换不增加、MG01 条件边界与候选许可/减法纪律；
  - [proposal.md](../openspec/changes/add-technical-3d-v092/proposal.md)、[design.md](../openspec/changes/add-technical-3d-v092/design.md)、[tasks.md](../openspec/changes/add-technical-3d-v092/tasks.md)：加入可选 MG01、Sculta 许可审查、候选预筛条件与 7.1–7.3 条件任务；
  - DG01 [proposal.md](../openspec/changes/add-generative-3d-v092/proposal.md) 与 [design.md](../openspec/changes/add-generative-3d-v092/design.md)：明确 MG01 不属于 DG，避免生成式三维与程序化几何混用。
- 其余 7 个 change 的 proposal/design 引用的 V0.9.2 设计链接已更新到 V0.9.3；既有发布单元边界不变。

## 4. 验证

- `npx -y @fission-ai/openspec@2.4.1 validate --all --strict`：**8 passed, 0 failed**。
- `node tests/architecture/check-docs.mjs`：**681 links / 0 broken**。
- `git diff --check`：通过。
- 本次不修改 Rust 运行时、Schema 或迁移；最新代码基线仍是 `b1ded8c` 的 **226 passed, 2 ignored**、Schema v14、28 张表。V0.9.3 新任务的验收证据均未产生，因此没有新增勾选。

## 5. 边界

- V0.9.3 仍是候选设计基线，S0/S0.5 尚未因本次文档更新自动冻结；新增 V093-T01/T02 blocking 未运行，Base 不能据此宣称完整发布。
- MG01 未启动，Sculta 未集成；GPL/商业分发审查尚未完成，不能因文档写入就把其视为可用依赖。
- 本次更新范围为 OpenSpec 规格/任务与 OpenSpec 基线文档；既有 ADR、技术架构约束和开发规范的正文仍沿用 V0.9.2 的历史声明及 V0.9.3 明文继承关系，未重写 ADR 包。
- 工作区另有未提交的 `docs/autov.html` 与旧 HTML 变更，不属于本次 V0.9.3 OpenSpec 更新，未纳入本任务结论。
