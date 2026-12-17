# S1 证据：V0.9.3 最小接口合同与测试向量

> 日期：2026-12-17（UTC+08:00）  
> 范围：S1 任务 2.8，为 V093-C01（有限语义目标寻址）与 V093-C02（L0/L1/L2 渐进说明、紧凑结构化观察）冻结纯契约与测试向量。  
> 结论：已加入纯契约模块与 12 项契约测试；不引入持久化语义事实、第二状态机、Host 协议变更或运行时依赖。生产 Composition/Compiler/ToolGateway/报告集成仍由任务 13.1、13.2 验收，任务 2.8 已勾选。

## 实现

- **有限语义目标寻址**
  - [semantic.rs](../contracts/autov-contracts/src/semantic.rs)：
    - `SemanticTargetQuery` 固定 Revision、Scene/Component/Model scope、Slot/Group/Role 语义键、模型或组件 Pack 版本与单/多选模式；
    - 复用 `SceneId/LayerId/TrackId/CueId`、`ComponentInstanceId`、`AssetId`、Model part/anchor 稳定引用；
    - `resolve_semantic_target` 只做纯解析：单对象歧义、空命中、锁定、多选超限、范围/版本不匹配返回结构化错误；多选结果按稳定 ID 排序，来源随结果返回；
    - 语义键不携带权限，不创建持久化标签表或第二可写事实；旧 Revision/Plan 不因模型换版被重定向。
  - [ids.rs](../contracts/autov-contracts/src/ids.rs)：增加 `ComponentInstanceId`、`PackId`、`CueId` 稳定 ID 类型。
- **能力说明与紧凑观察**
  - [observation.rs](../contracts/autov-contracts/src/observation.rs)：
    - `CapabilityDisclosure` 区分 L0 目的/可用性、L1 输入输出与取消能力摘要、L2 完整对象 Schema；
    - `CapabilityDisclosureRequest` 可固定期望版本/build hash，版本变化、hash 变化、层级不匹配均返回结构化错误；
    - `CompactObservation` 固定 actor/workspace/project scope、原领域状态、对象引用、阻断 Issue、授权缺口、未检查缺口、人工审阅状态、证据引用与完整报告入口；
    - 截断必须带 `omitted_count` 与完整报告引用；非截断不得虚构省略数量；摘要不会通过契约隐藏阻断错误或待审状态。
- **契约边界**
  - 新增类型只在 `contracts/autov-contracts` 导出；未接入 Host API、SQLite、Blob、Job 执行或 CLI。
  - 权限仍由 Policy/ToolGateway 校验；解析成功不代表授权、模型结构真实或知识主张成立。
  - 真实 `IssueRecord`、`ChangeImpactPreview`、`ArtifactManifest`、Component Pack/ModelManifest 的字段映射待后续任务接入；当前只冻结通用视图合同。

## 验证

- [semantic_contract.rs](../contracts/autov-contracts/tests/semantic_contract.rs)：**8 项通过**，覆盖唯一命中、歧义、多选排序与上限、空命中、锁定、组件 Pack 版本过期、component/model scope 校验、cue 目标。
- [observation_contract.rs](../contracts/autov-contracts/tests/observation_contract.rs)：**4 项通过**，覆盖 L0/L1/L2 形状、版本/hash/层级不匹配、截断保留阻断与审阅状态、截断/省略一致性和空字段拒绝。
- 全量串行测试：**238 passed, 0 failed, 2 ignored**。
- `cargo fmt --all -- --check`、`cargo clippy --locked --workspace --all-targets -- -D warnings`、架构/质量/安全/供应链检查通过；当前 28 张 Schema 表、10 个 Repository、82 个生产 Rust 文件、464 个文本文件、123 个依赖包。OpenSpec strict **8/8**，Markdown 链接 **691 links / 0 broken**。

## 边界

- 本次不实现任务 13.1/13.2；语义键接入 Composition 查询/命令/Compiler，以及 L0/L1/L2/紧凑观察接入 Host/IPC 和真实报告，仍需后续任务和实际证据。
- 语义解析没有 actor 或权限字段，不是权限检查器；调用方必须继续经过 Policy/ToolGateway。
- L1/L2 的真实 recipe、Slot、完整 Provider Schema 和生产报告字段尚未全部落地；合同允许承载，未伪造这些内容。
- 现有 ADR03/ADR08 已补充 V0.9.3 最小合同记录，未新增 ADR 包；V0.9.3 仍是候选设计基线，S0.5 合同冻结不等于完整 Base 验收通过。
- 本次没有 Schema、迁移或 Host 协议版本变化；当前代码基线仍为 Schema v14、28 张表。
