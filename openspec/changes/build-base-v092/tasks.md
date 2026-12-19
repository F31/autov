# Tasks

## 1. S0 证伪、选型与证据登记

- [x] 1.1 建立隔离的 `experiments/` Harness、统一证据模板与预登记阈值记录，登记 G01/G02/G03/G05/G06/GLink 的样本、检查与淘汰条件；验证：实验 README 与阈值清单可评审，依赖图检查证明实验代码不被生产应用引用。
- [x] 1.2 用同一最小 RenderSpec 实现 G01 三候选对照（Lumina、HyperFrames、rust-skia），测量中文排版、随机 seek、Alpha、安装/许可/安全/资源并记录实际 adapter；验证：对照报告含未测项与淘汰结论，仅冻结一个默认 2D Renderer 或停止受影响路径。
- [x] 1.3 建立 G02 标准媒体 fixture 与 oracle：CFR/VFR/PTS、半开区间、速度/转场、透明 Alpha、色彩、音频样本与音画脉冲；验证：fixture 与预期帧/样本结果固定并可重复比对，精确模式零非预期帧偏差。
- [x] 1.4 建立 G03 文档样例集（PPTX/PDF/扫描页/复杂图形/缺字体/损坏/宏/外链），验证保真/可编辑/混合导入、损失报告与安全拒绝；验证：无可靠页面渲染器时明确不标完整 PPT 支持，报告附样例与失败项。
- [ ] 1.5 建立 G05 一次性 AI 价值 Harness（主题/授权文档→检索→分镜→审核 recipe→真实二维+导入旁白→FFmpeg），记录 Token、人工修订、错误与失败；验证：Harness 只沉淀提案与证据，不成为正式 Runtime 或第二项目事实。
- [x] 1.6 建立 G06 可靠执行测试夹具：Host/IPC、CAS、Unit of Work、取消/进程树与 Blob/DB 各崩溃点；验证：故障注入产生可检测结果与对账证据，所有测试状态可追溯。
- [x] 1.7 使用隔离测试夹具验证 GLink 授权直链路径：文件类型/字节、取消、超时、签名脱敏、DNS/IP/重定向与 SSRF/超限；验证：失败不登记 ready 资产，生产内网规则不因夹具而开放。
- [ ] 1.8 对 oi-kit 与精简 Agent Loop 做同任务 PoC，检查结构化工具调用、取消、可恢复会话、预算计量、权限拦截、包体、许可与测试；验证：选定唯一内置 Runtime 或明确阻断，记录未通过项。
- [ ] 1.9 汇总 S0 证据并检查 Base 必要路径是否真实可行；验证：每个失败候选与未测项有记录；若无合格二维/媒体/文档/AI/可靠执行路径，则停止 Base 冻结并触发设计修订。

## 2. S0.5 最小契约与 ADR 冻结

- [x] 2.1 定义并测试 C01 Composition Core：场景、图层、轨道、源范围、关键帧、整数 Tick/Timebase、Sequential/Free 互斥模式与字段级权威表、迁移 fixture；验证：Schema/迁移/权限测试通过，Scene 冗余字段被拒绝或显式迁移。
- [x] 2.2 定义并测试 C02 Project Revision：单写、CAS、幂等、命令批次、采用命令、事务回滚与锁定；验证：真实 SQLite 故障注入覆盖中途失败全部回滚，并发提交仅一次成功。
- [x] 2.3 定义并测试 C03 Asset/Artifact：内容哈希、不可变引用、表示、staging/提交/GC/恢复与权利记录；验证：崩溃与缺失 Blob fixture 可检测或恢复，无伪成功。
- [x] 2.4 定义并测试 C04 Capability Core：`scene2d.render`、`media.probe`、`media.compose` 与 `source.fetch` 的合同、类型端口、探测、取消、错误和 fixture；验证：合同测试与真实最小 fixture 通过，语音相关合同仅保留接口而不纳入 Base 门禁。
- [x] 2.5 定义并测试 C05 Plan/Job：Operation/Preparation/Production typed envelope、canonical hash 测试向量、Job/Attempt、租约/检查点/结果、依赖声明结构；验证：同一完整输入产生相同 hash，估算与观察不改变 hash，非法 scope/body 被拒绝。
- [x] 2.6 定义并测试 C06 Effect/Authorization：本地默认范围、外发/收费/覆盖前授权、预授权档位、预算/未知远程、安全停止与撤销；验证：自授权、超范围、过期、撤销与并发消费 fixture 均按预期阻断或记录。
- [x] 2.7 形成 V09-ADR01 至 V09-ADR09 的 Base 核心子集决策记录，并将 Schema、测试向量与任务链接到对应决策；验证：ADR 评审通过，无重复权威规范或与 §30/§39 冲突的条款。
- [x] 2.8 冻结 V0.9.3 最小接口合同与测试向量（V093-C01/C02）：定义有限语义目标查询、唯一/多选解析、L0/L1/L2 渐进能力说明与 actor/scope 紧凑观察的纯契约，覆盖非法、过期、锁定、截断与不授予权限的边界；验证：契约测试通过，不引入持久化事实、第二状态机、运行时依赖或 Host 协议变更，实现仍保留在 13.1/13.2。

## 3. 平台底座与单写宿主

> V0.9.6 任务 14.1–14.2 已移除 SQLite v1–v14 运行时迁移链；3.3 等历史任务中的“迁移”记录只说明当时的切片，当前活跃 Schema 仅由 v16 单一基线创建，v15 通过显式离线迁移入口升级，其他旧数据库需一次性离线迁移或只读备份恢复。

- [x] 3.1 建立 Rust 工作区与目录边界（apps、kernel、contracts、components、providers、adapters、storage、packs、tests）与静态组件登记；实现分层依赖、循环依赖、禁止反向依赖的自动化检查矩阵并接入 CI，为每类规则保留违规 fixture；验证：Domain 不依赖 Tauri/MCP/SQLite/Provider SDK，Provider 不依赖 UI，违规 fixture 使 CI 失败，规则与《技术架构约束》逐条对应。
- [x] 3.2 实现 Core Host 的 OS 独占锁、工作区目录隔离、用户私有 IPC 与握手（workspace、协议版本、实例 epoch），并让桌面/CLI/MCP 只代理连接；验证：并发启动只存在一个 writer，协议不兼容与残留锁场景均有测试。
- [x] 3.3 实现 SQLite Schema、迁移、存储无关的 Unit of Work 与类型化 Repository 端口，组件共享实际事务且不能私自提交；验证：真实 SQLite 故障注入覆盖跨仓储回滚与提交一致性，Domain 单元测试不链接数据库。
- [x] 3.4 实现受管 Blob 存储、哈希去重边界、staging、原子移动、intent/commit journal、启动恢复与一致性备份/恢复；验证：崩溃点、磁盘不足、损坏与恢复测试通过，GC 不删除活动或保留对象。
- [x] 3.5 实现统一事件信封、事务 outbox、至少一次投递、event_id 去重与读取游标/快照回退；验证：重复投递不改变业务状态，过期游标返回完整快照提示，大媒体与凭据不进入 Payload。
- [x] 3.6 将《技术架构约束》中其余可机检条款落实为结构与自动化检查：禁止访问他者私有表、状态单主/禁止双写、Revision/Job/Policy 唯一写入、禁止第二事实来源、API/SPI/Schema 版本与迁移、OpenSpec 严格校验与文档链接；验证：每项规则有对应检查或架构测试，注入状态双写/越权表访问/破坏契约的 fixture 必须失败，无法自动化的条款登记人工检查点与负责人。
- [x] 3.7 建立 Rust 代码质量门禁：在 CI 中执行 rustfmt、Clippy、cargo check、cargo test，新增警告必须阻断且禁止全局 allow；检查生产路径无依据的 unwrap/expect/panic、unsafe 的安全不变量/注释/专项测试与有界异步/资源释放；验证：人为注入格式、Lint、类型、警告与测试失败均被阻断，局部例外有原因与评审，命令和版本可复现。
- [ ] 3.8 建立 Vue 3/TypeScript 代码质量门禁：启用严格类型检查，在 CI 中执行 ESLint、Prettier、vue-tsc、前端单元测试与正式构建，检查避免 any 泄漏、隐式类型、重复权威状态与无效 Watcher；验证：人为注入类型、Lint、格式、测试和构建失败均被阻断，前端调用统一经 IPC 契约且不直接修改核心数据。
- [x] 3.9 建立供应链与安全 CI 基线：依赖漏洞与许可/SBOM 检查、密钥/令牌扫描、禁止提交敏感地址与调试残留、外部进程参数化检查；验证：注入测试密钥、已知漏洞依赖或不允许的许可证时流水线失败，检查规则与编码质量标准和安全边界一致。

## 4. 内容、导入与权利

- [x] 4.1 实现 Content Hub 的 SourceAsset、MediaAsset、Artifact、Representation、AssetUsage、血缘与 RightsRecord 领域/持久模型和公开 API；验证：引用固定哈希、替换素材显式 rebind、Proxy 用途限制与历史不变测试通过。
- [x] 4.2 实现 ImportSession 与 ImportReport，完成流式哈希、类型探测、必要 Proxy/Thumbnail、安全检查与格式支持报告，且导入不创建项目/Revision/Analysis/Job；验证：本地素材导入 E2E 与损坏/超大文件测试通过。
- [ ] 4.3 实现 PPTX/PDF 混合导入、逐页 visual_only/editable/mixed 标记、备注/音频/时间读取、复杂对象扁平化与损失报告，以及缺失字体/动画降级/外链检测；验证：G03 样例集导入报告可复现，无可靠渲染器时不标完整支持。
- [x] 4.4 实现 Base 授权直链导入的 OperationPlan、UI 目的与权利确认、受控下载/探测、每跳 DNS/IP/重定向验证、签名 URL 脱敏与失败清理；验证：GLink 安全夹具与真实测试源通过，失败/取消/超限不登记 ready 资产。
- [x] 4.5 实现 CSV/JSON 数据类型探测、Schema/行数/来源校验、稳定键与缺失/重复/单位/NaN 诊断，并登记数据快照；验证：类型化导入 fixture 通过，异常行不被静默丢弃。
- [x] 4.6 实现 RightsRecord 的未知值、商用/分发/署名约束与 GC 清理预览，确保活动 Job、计划、历史 Revision、用户锁与已交付物为根；验证：权利测试与 GC 根集/恢复测试通过，清理先预览后执行。
- [x] 4.7 实现 Base 最小 KnowledgeEntry、授权文档登记、标签/关键词/直接引用检索、权限过滤与撤销状态；验证：固定中文术语样例有召回与来源定位，跨项目访问被拒绝，索引可重建。

## 5. 创作 IR、Revision 与创作包

> V0.9.6 任务 14.1 已移除 Composition v1–v6、Component Pack v1–v6 的运行时读取与迁移；5.9–5.19 中“保持只读兼容/迁移”的描述仅记录当时切片，当前运行时只接受当前 Schema，历史数据需一次性离线迁移或只读备份处理。

- [ ] 5.1 实现 Project、VideoGoalSpec、Revision、分支头与 `apply_commands`/`preview_commands`：单写、CAS、幂等、原子批次、结构化 diff、撤销/重做与手工锁；验证：V09-T01/T02 与 CAS/回滚/重放测试通过，非法命令无部分提交。
- [ ] 5.2 实现 C01 当前基线 Schema：Scene 不存可写顺序/placement_mode，主场景轨使用 Sequential/Free tagged union，Scene/Track/字幕/口播引用完整且投影确定；验证：当前基线拒绝旧式冗余字段，一次性离线迁移/只读保留 fixture 通过，无损切换与不可表达拒绝测试通过。
- [ ] 5.3 实现统一时间模型与解析器：局部/全局时间、半开区间、固定与自动时长、转场重叠、速度、源范围、Cue 与手工锁；验证：冲突返回结构化错误且不静默截断，解析结果与 G02 oracle 一致。
- [ ] 5.4 实现创作方案/脚本分镜/动画编辑/时间轴共享的只读投影及按稳定 ID 联动的 UI 命令适配，拖拽只形成草稿并在提交时生成同一命令；验证：视图往返不产生第二份可写事实，模式转换只改主轨权威，EditorContext 不进入创作事实（R4 交互由 15.3 验收）。
- [ ] 5.5 实现 ComponentInstance、Slot、数据绑定、稳定子对象、人工覆盖、Detach 与 2.5D 等距组件；验证：参数级编辑、E1/E2/E3 损失确认、Detach 往返与 2.5D 渲染测试通过。5.9 已准备 ComponentInstance 最小合同，5.10 已接入受信任注册 Pack 与 InstantiateComponent 命令，5.11 已实现模板 Layer/动画展开并接入 Compiler，5.12 已加入 SetComponentSlot/SetComponentDataRef 与组件级手工锁，5.13 已加入固定 DatasetSnapshot 的柱状图/文本列表数据绑定与 Compiler 展开，5.14 已加入 Detach 预览/损失报告与新 Revision 固化，5.15 已加入人工子对象覆盖与组件级 E1/E2 可编辑性声明，5.16 已加入组件级 style_override 与 animation_intent，5.17 已加入覆盖属性独立手工锁，5.18 已加入 2.5D 等距示意标记与主 2D Renderer 渲染子集，5.19 已加入 2.5D 等距叠层/拆解示意模板；按 V0.9.6 重构，旧版本兼容链由 14.1 收敛，不再作为后续实现要求；更广图表/算子、数据集交互编辑、2.5D 路径/流模板、UI 徽章/样片水印与真实视觉 golden 仍待验收。
- [ ] 5.6 实现 Template/Brand/Component/ScenarioKit 包加载器与 Slot Schema、版本/哈希/许可、允许特性、升级 diff 与显式迁移；验证：旧 Revision 绑定旧包版本，非法代码/网络/未审核组件被拒绝，升级迁移测试通过。5.10 已准备 Component Pack 最小清单、Slot Schema 与 Content 受信任注册，5.11 已加入 Pack schema v2 展开模板，5.13 已加入 v3 数据集模板；Template/Brand/ScenarioKit 加载器、完整许可/SBOM 分发、升级 diff 与显式迁移仍待验收。
- [ ] 5.7 实现受限 DSL 的 Parse→Schema/权限/引用/时间校验→CompositionCommand[] 链路与 JSON pointer 诊断；验证：未解决 Cue/数据引用与部分失败用例被拒绝，未采用提案不进入生产编译。
- [ ] 5.8 实现视觉页覆盖命令与编辑器入口：原页面 Blob、裁剪区域、遮罩、文字/图片、放大、高亮与撤销；验证：覆盖不改变原页面，报告标明“覆盖编辑非源对象恢复”，拖动/撤销/重新打开测试通过。
- [x] 5.9 准备 ComponentInstance / stable subobject 最小 IR 合同（5.5 子集）：在 Composition Schema v2 中加入实例的 pack 版本/hash、component id、稳定子对象、类型化 Slot 值与 Dataset 引用，保留 v1 只读与无损迁移；Compiler/Renderer 对未展开实例显式拒绝，语义目标归属校验固定实例与 pack 版本。验证：v1 迁移/伪装 v1 含组件/实例/Slot 约束、命令升级与场景引用阻止、Compiler/Renderer 拒绝与组件语义解析测试通过。不含人工覆盖、Detach、包加载、展开渲染与 2.5D。
- [x] 5.10 准备 Reviewed Component Pack 最小清单、受信任注册与 InstantiateComponent 命令（5.5/5.6 子集）：SQLite Schema v15 新增 Content 组件包记录；清单校验版本/哈希/许可/允许特性/Slot Schema 与语义声明；仅受信任通道可注册不可变 Pack 版本；项目初始化与命令批次必须对照已注册 Pack 校验实例与 Slot；实例数据/资产引用校验并记录使用。验证：清单哈希/往返/负向 Slot、Host 注册/列表/不可变、命令成功/未注册/非法 Slot/错误 data_ref/项目初始组合及存储篡改测试通过。不含 Template/Brand/ScenarioKit、升级 diff/迁移、组件展开渲染、人工覆盖/Detach/2.5D。
- [x] 5.11 实现 Component Pack 声明式展开模板与 Compiler 确定性展开（5.5/6.1 子集）：Pack schema v2 增加受控 Text/Rect/Image Layer 与数值动画模板、Text/Number/Asset Slot 绑定、默认值、父子/动画目标校验；v1 清单保持可读但不可展开；Compiler 按已注册 Pack 展开为派生 RenderSpec 原生层并清除组件实例，Pack 哈希进入 Plan 依赖，计划资产校验基于实际展开结果。验证：模板结构与绑定、旧 Pack 兼容、默认/显式 Slot、父子/动画、层 ID 碰撞、缺失 Pack/无模板/data_ref 拒绝、编译输出与生产计划展开测试通过。不含 data_ref 数据集行映射、人工覆盖/Detach、2.5D、Template/Brand/ScenarioKit、升级 diff/迁移。
- [x] 5.12 实现组件参数编辑命令与组件级手工锁（5.5 子集）：Composition v3 为 ManualLock 增加组件实例/Slot 目标及 ComponentSlot/ComponentData 属性；新增 `SetComponentSlot`、`SetComponentDataRef`；应用用例在纯命令应用后按已注册 Pack 校验 Slot 类型/必填/范围与锁 Slot 存在性；锁冲突返回结构化拒绝，显式解锁后继续编辑。验证：v2→v3 迁移、旧版本夹带组件锁拒绝、Slot/Data 更新、未知 Slot/类型/范围、Slot/Data 锁冲突与解锁、批次先实例化再编辑、编译展开使用更新 Slot、错误 Dataset 类型回滚测试通过。不含 data_ref 行映射、人工子对象覆盖、Detach、升级迁移、2.5D。
- [x] 5.13 实现受控 DatasetSnapshot 数据绑定与 Compiler 展开（5.5/6.1 子集）：Pack schema v3 增加柱状图/文本列表数据集模板；DatasetSnapshot 校验稳定键/行数/列/类型/单位/文本上限/诊断；Plan 通过 BlobStore 解析固定 data_ref 快照并校验 DatasetAsset/Original 或 Mezzanine 表示；Compiler 按稳定键生成派生层并把数据集哈希写入 Plan 输入；缺失/重复/负值/非法单位/超限/层碰撞拒绝，不伪造、不截断、不静默忽略。验证：DatasetSnapshot 有效与负向校验、v2 兼容与 v3 数据集模板、柱状图/文本列表展开、重排与删行稳定 ID、缺失或损坏 Blob、缺失输入/列/值、单位/行数/文本/类型/重复键拒绝、Compiler 依赖哈希与应用生产计划测试通过。不含折线图/任意算子/排序、行级动画、表达式、人工覆盖/Detach、2.5D、升级迁移。
- [x] 5.14 实现 Component Detach 预览、损失报告与原生固化（5.5 子集）：新增 `DetachComponent { instance_id, preview_hash }`；Host API 协议 4 增加只读 `PreviewComponentDetach`；预览输出派生原生层/动画、将移除的组件级锁与 Slot/Dataset/Pack/稳定子对象损失，确认用预览哈希校验；应用用例解析固定 Pack 与数据集，命令上下文支持同批参数修改后 Detach；新 Revision 固化原生对象并移除组件，旧 Revision 仍保留组件并可展开。验证：预览不改写 Revision、损失清单、确定性哈希、确认固化、过期预览拒绝、缺少上下文、数据集 Detach、Host 预览/ApplyCommands、旧 Revision 再展开与 Adopt 路径拒绝 Detach 测试通过。不含人工子对象覆盖、style/animation intent、2.5D、Pack 升级迁移与隐藏恢复旁路。
- [x] 5.15 实现人工子对象覆盖与组件级 E1/E2 可编辑性声明（5.5 子集）：Composition v4 为 ComponentInstance 增加 `manual_override`，新增 `SetComponentOverride`/`ClearComponentOverride`；Component Pack v4 声明 E1/E2 级别与操作集合（SetSlot/SetDataRef/Override...），按模板 Layer 类型、动画冲突与 Slot/锁依赖校验；Compiler 在静态模板层应用覆盖，Dataset 行只读；Detach 将覆盖固化并报告 `ManualOverrides` 损失；旧 Composition v1–v3 与 Pack v1–v3 保持只读兼容。验证：覆盖值/属性/子对象与 Editability 级别/操作校验、v3 夹带覆盖拒绝、Slot 更新被覆盖拒绝、覆盖与 Slot 锁双向冲突、动画属性与 Dataset 子对象覆盖拒绝、编译应用、解包冲突与 Detach 损失测试通过。不含 style_override/animation_intent、覆盖属性独立手工锁、2.5D、组件 E3 操作与通用 Scene/Layer 编辑性模型。
- [x] 5.16 实现组件级 `style_override` 与 `animation_intent`（5.5 子集）：Composition v5 为 ComponentInstance 增加 `style_override`/`animation_intent` 与 `SetComponentStyleOverride`/`ClearComponentStyleOverride`/`SetComponentAnimationIntent`/`ClearComponentAnimationIntent`；Component Pack v5 声明命名 Style（仅静态子对象 Color/Opacity）与 animation intent（静态子对象关键帧集合），Editability 增加 E2 `SetStyleOverride`/`SetAnimationIntent`；style 先于 manual_override 应用，manual 优先；animation intent 替换模板默认动画；Slot 更新/锁与 style 覆盖、manual 覆盖与选中 intent 动画、未知选择与旧 schema 夹带结构化拒绝；Detach 报告 `StyleOverride`/`AnimationIntent` 损失并固化。验证：Pack/Composition 合同、v4→v5 迁移、v4 夹带拒绝、style/intent 声明与实例选择、命令、Compiler 展开与 manual 优先、Slot/锁冲突、Detach 损失测试通过。不含 style 字体/几何/表达式、animation intent 参数/缓动/时长缩放、2.5D、Dataset 行样式、覆盖属性独立手工锁。
- [x] 5.17 实现覆盖属性独立手工锁（5.5 子集）：Composition v6 为 ManualLock 增加 `ComponentOverride` 目标（`subobject_id`/`override_property`）并保留 v1–v5 读取迁移；`SetComponentOverride`/`ClearComponentOverride` 对被锁的实例/子对象属性返回 `component_override_locked`；AddManualLock 在应用用例按固定 Pack 校验静态目标、Layer 属性支持、Editability 操作声明与当前生效动画冲突；锁按实例/子对象/属性精确匹配，不同属性独立；Detach 移除并报告全部组件级锁。验证：Composition 合同 v5→v6 迁移与 v5 夹带覆盖锁拒绝、锁目标/重复/字段互斥校验、命令 Set/Clear 保护、应用级不支持属性/Dataset 行/未声明操作/动画属性拒绝、Detach 锁损失测试通过。不含 style/animation 独立锁、2.5D、Pack 升级 diff 与通用对象编辑性模型。
- [x] 5.18 实现 2.5D 等距示意标记与主 2D Renderer 渲染子集（5.5 子集）：新增 `IllustrationKind::Isometric2p5d` 与 `2.5d` 特性绑定；Component Pack v6 声明 `ComponentDefinition.illustration`，校验 `illustration` 与 `required_features`/`allowed_features` 一致；Composition v7 增加 `illustration` 展示标记并保留 v1–v6 迁移；Compiler 将组件实例的 2.5D 示意标记传播到派生 Composition/RenderSpec；Detach 预览与固化保留标记；等距几何由既有 Rect/Layer 的旋转/缩放/层序表达，继续复用唯一主 2D Renderer。验证：Pack feature/marker 一致性、旧 Schema 夹带拒绝、Composition v6→v7 迁移、Compiler RenderSpec 标记、Detach 标记保留、Skia 实际等距旋转/缩放渲染像素测试通过。不含真实 3D 深度/遮挡/相机、自由透视、2.5D 叠层/路径/拆解专用模板、UI 展示与黄金性能门禁。
- [x] 5.19 实现 2.5D 等距叠层/拆解示意模板（5.5 子集）：Component Pack v7 增加 `IsoStack` Layer 模板（`plate_count`/`plate_width`/`plate_height`/`plate_gap`/`color`，支持 Number Slot），要求 2.5D 示意标记；模板校验限制 1–8 整数板数、正尺寸、非负间距，禁止父层/子层与动画目标；Compiler 展开为稳定 `component-iso-*` 层 ID 的等距 Rect 层，支持 Transform/Opacity/Color/Width/Height 覆盖与 Style；Detach 固化板卡并保留标记；Illustration 提供 label/notice/is_real_3d 供 UI/样片元数据标注。验证：Pack 合同（模板边界/标记/旧版夹带/覆盖支持）、展开（板卡几何、间距、Style/manual 优先级）、Detach、Compiler 与生产计划展开测试通过。不含叠层 Text/Asset/CornerRadius 覆盖、嵌套叠层、路径/流模板、UI 水印绘制与视觉 golden。

## 6. 编译、主二维渲染与媒体

- [ ] 6.1 实现纯 Compiler：必需输入检查、recipe 有界展开、类型端口匹配/有限转换、默认绑定、图校验与缺口输出；验证：缺失输入返回 missing_inputs，循环/超限/不兼容测试不触发外部执行，重复编译结果一致。
- [ ] 6.2 通过 S0 选定的适配器接入主 2D Renderer，实现 RenderSpec、中文排版/字体回退、图层/变换/Alpha/关键帧、帧 seek 与 2.5D 组件；验证：G01 中文、透明、随机 seek 与固定环境视觉 golden 通过，只保留一个默认实现。
- [ ] 6.3 实现 FFmpeg Worker 的探测、解码、截剪、拼接、转场、叠加、音频混合、字幕/安全区、响度与编码/封装，保持受控参数与分阶段进度；验证：G02 媒体 fixture 与音频/视频样本通过，StreamCopy 边界报告准确，近似模式有标识；未实现 SmartCut 时精确裁剪仍由已批准重编码通过。
- [ ] 6.4 将精确帧与音频样本合同实现到 Resolved Timeline、渲染段与媒体管线：帧格计算、VFR 映射、音频样本起止、编码延迟补偿和 mux 时间戳；验证：精确裁剪零非预期偏差，音画同步达到冻结阈值，负时间/空段/溢出被拒绝。
- [ ] 6.5 实现预览：与最终生产共享 IR/时间/渲染语义，支持低分辨率或 Proxy 但跳过项受限，快速 UI 近似明确标识并可切换实际渲染帧；验证：预览与最终关键帧/字幕/取景一致，近似预览不被用于交付。
- [ ] 6.6 实现预览/最终缓存键、依赖声明、段级缓存、命中记录与失效传播，区分声明依赖与观察依赖；验证：局部修改复用独立段，全局品牌/跨段 Cue/字体/Provider/许可变化正确失效，未声明依赖显式标记。
- [ ] 6.7 实现资源水位、Worker 进程树终止、临时盘/内存限额、进度聚合与按需卸载系统拥有的 Worker；验证：低磁盘告警/拒绝、取消延迟与峰值资源测试通过，外部自管服务不被强杀。
- [ ] 6.8 实现 H0 无独显软件路径与媒体软件编码回退，实际探测硬件编码能力；验证：无独显环境经真实样片验证，记录真实设备/软件路径，不宣称 GPU 加速。

## 7. 双计划、授权与可靠执行

- [x] 7.1 实现 PlanEnvelope 与 Operation/Preparation/Production 的 typed plan、scope/purpose/body 校验和计划持久化；验证：工作区 Operation 不创建项目、项目 Production 固定 Revision、非法组合与资源越权被拒绝。
- [x] 7.2 实现 canonical 序列化与 plan hash，解析默认预算/质量/有效期/排序规则并排除 plan_id、Job、授权凭证、估算、执行记录与自身 hash；验证：C05 固定测试向量一致，修改成本/目的地/图/期限产生新 hash。
- [x] 7.3 实现 PlanEstimate、RouteDecision 与审批快照关联，确保估算/观测不改变计划身份；验证：刷新估算不改变 hash，过期/不匹配快照不能启动 Job，专家诊断能解释路线与缺口。
- [x] 7.4 实现 Policy 决策、ApprovalGrant 签发/校验/消费/撤销、reserved/committed/released/unknown 账本与 policy epoch；验证：可信 UI 之外不能签发，Agent/MCP/Skill/知识不能扩权，撤销停止未来步骤并保留历史。
- [x] 7.5 实现 `start_preparation`/`start_production` 单事务：授权消费、预算预留、Job、Outbox、幂等与全部回滚，外部调用在提交后执行；验证：故障注入任一点回滚、重复请求返回原 Job、无重复扣费。
- [x] 7.6 实现 Job/JobNodeAttempt 状态机、唯一计划引用、CAS 认领、Lease/epoch、心跳、取消/提交竞争裁定、终态不可回退；验证：恢复/重试不改图，取消/提交竞争只有单终态，技术成功与人工审阅分离。
- [ ] 7.7 实现 Worker 协议与进程管理：只写 staging、不持 DB 权限、限制长度/超时/资源/日志、取消进程树、校验输入句柄与输出格式；验证：退出/超时/迟到结果/路径越权测试通过。
- [x] 7.8 实现 Blob/DB 提交协议、启动恢复、未知远程对账与远程 operation_id/请求指纹持久化；验证：staging/rename/DB 各崩溃点和远程超时 fixture 可恢复或明确失败，未知费用不被释放或重复提交。
- [x] 7.9 实现 CapabilityRegistry 与能力快照：Provider/能力/版本/健康/特性/设备探测、未知能力不标支持、资源忙与未安装区分；验证：声明与实际冲突取可验证交集，探测副作用走授权，快照哈希可追溯。

## 8. 桌面、CLI、MCP 与分发接入

- [ ] 8.1 实现 Tauri 2 桌面壳、受控 IPC 代理、最小 capability 与 R4 项目工作台信息架构（创作方案/脚本分镜/动画编辑/时间轴、素材、预览、检查、任务、交付、设置）；验证：桌面不启动第二核心、不开任意 Shell/路径/DB，项目视图通过稳定 ID 联动；R4 细部交互由 15.3/15.4 验收。进展（2026-12-18）：新增独立 `apps/desktop/src-tauri` Tauri 2.13.1 最小桌面壳，`host_request`/`workbench_context` 命令经既有 HostClient/connect_or_start 转发到唯一 Core Host，不直接访问 SQLite/Blob/Shell/任意路径；capability 仅 `core:default`；debug 构建、fmt、严格 clippy 通过，桌面进程启动冒烟保持运行 5 秒。未完成：完整 R4 工作台信息架构/真实 GUI 交互验收、Windows 安装器、代码签名、升级/回滚与 H0 设备验收；进展补记：MPL-2.0 已加入全局 allowed_licenses（440 包 cargo audit 0 漏洞、桌面 SBOM current、供应链检查通过）；release 桌面构建已通过并重建嵌入最新 workbench（4m57s，autov-desktop.exe 18,505,728 字节）；桌面壳已纳入 7 二进制部署包（含 MPL 许可/NOTICE/desktop lock/SBOM，manifest 14 文件、15 条校验和全部通过，zip SHA-256 3258026d277daf6758ce7cdf273cadd6c922f80f93f162f6d8e298e5be85f221）；解压包桌面进程 5 秒启动冒烟通过；任务保持未完成。证据见 [Tauri 桌面壳报告](../../../reports/S1-2026-12-18-v096-desktop-shell.md) 与 [二进制部署包报告](../../../reports/S1-2026-12-18-v096-binary-release-package.md)。
- [ ] 8.2 实现普通/专家界面：无 LLM 隐藏 AI、错误显示发生什么/影响/下一步、缺失字体/素材/能力/授权/磁盘与最近 Revision/Job 恢复入口；验证：用户任务测试与无指导路径记录问题并修复，专家可查路线/授权/缓存证据。
- [ ] 8.3 实现 CLI 共享应用契约：JSON 输出、明确退出码、`--wait` 或返回 job_id、非交互授权错误、可信审批渠道与 stderr 脱敏；验证：CLI 与桌面相同 Revision 校验和 Job 行为，离线/未授权路径结构化退出。
- [ ] 8.4 实现 MCP 高层工具子集、Resources、统一错误、普通 Job 轮询与可选 Tasks 协商，并完成一个真实宿主 Plugin/Skill 接入；外部目录保持稳定高层工具，不逐一暴露内部函数或新增重复 inspect/execute 入口。验证：外部宿主完成目标/导入/提案/授权/生产/验收路径，断线不取消 Job，不自授权、不传大媒体。
- [ ] 8.5 实现能力包与宿主 Skill 的安装、版本/哈希/许可/SBOM 校验、启用/禁用/卸载与历史可读处理；验证：恶意包/不兼容包被拒绝，移除可选包后历史可读、重渲染提示缺口，Base 无包仍可编辑导出。
- [ ] 8.6 实现设置中的本地路径、缓存、模型连接、能力包、隐私与诊断入口，支持关闭遥测/远程 Provider/后台分析；验证：设置为空或不可用时核心路径仍工作，日志与诊断包默认脱敏。

## 9. 分析、长转短与黄金 B

- [ ] 9.1 实现 TranscriptArtifact、ContentOutline、ClipCandidateSet、ReframePlan、VisualTagSet 与 PublishMetadataDraft，候选绑定源版本/分析版本/时间范围/Cue 并带评分理由与审阅状态；验证：分析不直接改 Composition，候选可回溯，采用经命令创建新 Revision。
- [ ] 9.2 实现作者 SRT/VTT 优先路径、用户标记/章节/静音/时间窗基础候选与“无可用字幕/语音能力”限制报告；验证：无 ASR 时仍完成作者字幕智能候选，不把手动选择冒充智能路径，不伪造转录。
- [ ] 9.3 实现长视频分块分析、重叠语境、检查点、coverage/partial/final、跨块合并去重排序与中断恢复；验证：Worker 中断后可继续，旧候选在源/字幕修订后 stale，已采用候选不被覆盖。
- [ ] 9.4 实现基础取景与 16:9/9:16 变体共享分析、关键内容安全区校验与独立交付重试；验证：黄金 B 横竖两版真实输出，手工/预设取景可校正，关键内容遮挡有提示。
- [ ] 9.5 完成黄金 B 端到端 Base 路径（作者字幕/真实智能候选→构图/字幕→MP4/SRT/封面/文案/来源），不依赖 Speech S；验证：真实长视频样片、候选/分析复用记录与成品验收证据齐全，缺字幕时按限制处理。

## 10. Agent、ContextBuilder 与最小知识/偏好

- [ ] 10.1 集成 S0 选定的单 Agent Runtime，实现向导/辅助/自动模式、最大步骤/时间/费用/重复失败阈值、取消与会话恢复；验证：AgentRun 中断不取消已授权 Job，达到预算或需新授权时安全停止并报告待处理项。
- [ ] 10.2 实现 ContextBuilder：当前 Goal/Revision、授权资料、Playbook/Skill/ScenarioKit、能力摘要、显式偏好、来源/版本/权威级别/理由/截断/token 计数与三级渐进工具说明（L0/L1/L2）；验证：完整工具 Schema 按需加载，越权/跨项目资料不进入，远程调用前复验数据与目的地。
- [ ] 10.3 实现审核 recipe 注册表与 M1 CreativePlanner：候选检索、结构化提案、Slot 填写、Compiler 校验/默认绑定、固定优先序与用户偏好、结构化缺口；按确认目标选择 recipe，优先复用已有合法资产与已声明可选分支，仅对缺口产生 Preparation。验证：至少两种审核 recipe 完成真实绑定，提案不可提交任意 DAG，缺口不伪造素材，已有旁白不触发 TTS。
- [ ] 10.4 实现 Agent 工具循环与 ToolGateway：结构化错误、有限修订、写操作必须走命令、手工锁不可覆盖、审批请求不能由 Agent/MCP 签发；验证：循环/重复失败被限制，越权工具/资源被拒绝，提案与 Revision 审计可追溯。
- [ ] 10.5 实现最小知识检索与偏好/工作记忆：标签关键词直接引用、来源页/段/时码、权限过滤、T0–T3 标识；UserPreference 显式增删改查与关闭，AgentRun 工作记忆恢复时重新核对当前 Revision/授权/Job（项目自动摘要属于 K01，不在 Base 实现）；验证：固定中文术语召回、偏好不授权、历史 Revision 不受影响、没有全文/向量仍可运行。
- [ ] 10.6 实现基础经验统计与审核 Playbook/案例读取，慢环只记录或展示经过审核的证据；验证：单次成功不改路由/Policy/模板，统计与执行记录可核对，K01 功能不被提前引入。
- [ ] 10.7 完成黄金 A 的 Agent/M1 路径与同一素材不同目标验收：真实选择不同审核 recipe、自动绑定、可编辑成片、用户修改形成同一类 Revision，并验证不可用能力/缺素材时正确拒绝；验证：真实成片、提案/图/执行记录与 G05 对比证据齐备。

## 11. 质量、交付与 ScenarioKit

- [x] 11.1 实现 AcceptanceReport 的 Goal/Revision/Plan/Job 关联、必需产物、技术/政策/损失/警告、technical/review/delivery 状态与证据引用；验证：Job 成功而审阅 pending 时不得 accepted，Revision 修改后旧报告不继承，Agent 声明不能替代报告。
- [ ] 11.2 实现 Q0 确定性检查与 Q1 有限诊断：输出解码/帧数/时长/流/字幕/静音/响度/同步/色彩/合同与缺字/溢出/遮挡风险/缺件/参数定位；验证：严重失败阻止技术成功，IssueRecord 可定位，修改复验后状态正确变化。
- [ ] 11.3 实现 DeliveryProfile、DeliveryRevision、画幅/字幕/品牌覆盖与独立变体重试，禁止在 Delivery 复制创作事实；验证：横竖变体引用同一 Composition Revision，内容/镜头结构变化必须新 Revision。
- [ ] 11.4 实现 PublishKit 版本目录、视频/字幕/封面/metadata/provenance/acceptance/manifest、无字幕 not_applicable、changes.json 与文案修改复用 Blob；验证：旧版保留、文案变化视频哈希不变、外部导出目录可独立校验。
- [ ] 11.5 打磨三套 Base ScenarioKit（技术知识/培训解说、企业产品/解决方案介绍、课程长视频切片），含审核 Skill/Playbook、有限参数化组件、固定 recipe、合法示例资产与检查规则；验证：每套有真实样片、参数修改、来源/示意审阅记录，未增加额外模板数量门禁。
- [ ] 11.6 实现来源/示意审阅模式：SourceEvidenceRef/claim_id、measured/sourced/illustrative 标识、待核查主张页/段/时码定位、审查标记烧录策略；验证：无证据“真实结构”不能通过，用户接受不等于事实核实，审查定位准确。
- [x] 11.7 实现外部路径导出：临时文件+原子替换、显式覆盖确认、export receipt 与脱敏；验证：失败不破坏已有文件，外部目录不作为 Blob 权威，覆盖需授权。

## 12. Base 集成、安装与发布验收

- [ ] 12.1 完成黄金 A 的真实 Base 端到端（PPTX/PDF/图片/视频→文档页/转场/口播导入或采用音频/Cue→预览→16:9 MP4+字幕+来源），覆盖转换损失、旁白驱动时间轴、Proxy 不进入正式输出；验证：真实样片与验收报告齐全，导入旁白路径不依赖 TTS。
- [ ] 12.2 完成无 LLM 向导路径与 Agent 路径的同素材/同 IR 对照，至少一组自然语言目标→真实成片无需手选 Provider；验证：两条路径可编辑结果一致，未配置模型时无 AI 按钮且无功能阻塞。
- [ ] 12.3 在 H0 目标设备完成离线安装、首次成片、无独显/无 TTS/ASR/3D/生成包运行、设置与恢复路径验证；验证：按预登记阈值记录启动/空闲/编辑/预览/取消/成片指标与失败样本，不宣称未测的 GPU 加速。
- [ ] 12.4 执行 Base 安全与分发审计：越权、SSRF/DNS rebinding、路径穿越、宏、恶意包、凭据脱敏、许可/SBOM、安装/升级/回滚；验证：安全阻断与隔离证据齐全，无法隔离的不可信扩展被禁用。
- [ ] 12.5 执行 §39.3 中 Base 适用的全部 blocking 用例（含 V093-T01/T02 与 V096-T01～T08）与 Base 实际路径的 E 类 G05/V091-T09/V091-T21 证据，逐项记录 fixture/构建/设备/输入输出/轨迹/失败/审阅；验证：blocking 全部通过、E 证据齐全，挑战指标单独记录且未篡改验收。
- [ ] 12.6 执行目标用户任务测试（A/B 每场景至少 5 名探索用户、无指导完成率/修订次数/成本/失败记录）及无知识/有知识对照；验证：报告明确样本局限、失败样本与结论，不以小样本宣称领先。
- [ ] 12.7 核对 Base 发布清单：B01–B10、R4 对 B01/B02/B03/B05/B07/B08/B09/B10 的约束与 §39 证据对应、S/D/G/P1 独立门禁未混入、未安装能力不被宣称、文档/ADR/当前基线迁移/SBOM/许可清单完备；验证：发布评审通过后才可将本 change 标记完成并归档，任何未通过项保持未完成。进展（2026-12-18）：发布版本须提供二进制部署包；新增 `scripts/package-release.ps1`、`deployment/README-windows.md`、`docs/development/release-packaging.md` 与 `.github/workflows/release-package.yml`，release 构建六个可执行文件并生成带 manifest/SHA256SUMS/SBOM/LICENSE 的 zip 与 `.zip.sha256`，解压复验与 `autov.exe --help` 冒烟通过（本地包 autov-0.1.0-x86_64-pc-windows-msvc.zip，SHA-256 d38dc1ecc4305de06c543348e5b3edbac29bc203f95691c2930d102713bd7191；本地因用户删除旧文档导致跟踪树 dirty=true，正式发布需从干净提交重建）。补记：部署包已含桌面壳（7 个二进制、notices/MPL/desktop lock/SBOM）和随包 install.ps1/uninstall.ps1，解压后临时目录安装、安装后 CLI 启动、卸载保留 workspace 均通过；仍未完成：代码签名、MSI/EXE 图形安装器、完整 H0 安装/升级/回滚验收与发布评审；12.7 保持未完成。
- [ ] 12.8 按《开发规范》第 11 节执行 Base 全量架构漂移与职责边界审计：架构偏移、职责越界、状态双写、循环依赖、重复实现、过度设计、未经批准的技术路线变化、范围与证据边界；同时按《编码质量标准》检查质量门禁、任务结束报告与变更清洁度；验证：检查表逐项有结论与证据，发现的偏移在本任务内修复，任何例外有 ADR、负责人、失效条件与补偿测试，未运行测试未被标记通过、未完成功能未被标记完成。

## 13. V0.9.3 收敛优化

- [ ] 13.1 实现有限语义目标寻址（V093-C01）：基于 2.8 最小合同，在现有 Composition 查询/命令与 Compiler 中支持显式 ID 和已声明 Slot/Group/Role 语义键，固定 Revision、作用域与 Pack/Model 版本；只做有限查询，不新增标签数据库、任意表达式或语义引擎。现有 Scene/Layer/Track 归属校验由 13.5 先行，Component Pack/ModelManifest 语义声明源由 13.9 准备，ComponentInstance IR 与组件范围归属校验由 5.9 准备，受信任 Pack 注册与 InstantiateComponent 由 5.10 接入，Compiler 的组件模板展开由 5.11 准备；剩余 Host 语义查询、Compiler 语义目标固定解析与模型实体接入待验收。验证：唯一命中提交具体 ID，空/歧义/越权/锁定/过期拒绝，多选预演，模型换版报告映射缺口，旧 Revision/Plan 不重定向，Worker 不动态解析；保留 V093-T01/V09-T02 证据。
- [ ] 13.2 实现三级渐进能力说明与紧凑结构化观察（V093-C02）：基于 2.8 最小合同，复用能力查询、组件 Schema、Playbook 与既有 Job/报告投影，提供 L0/L1/L2、actor/scope 摘要、截断标记、阻断/待审保留与完整报告入口；不新增 Observation 服务或第二状态机。当前能力目录 L0/L1 适配由 13.6 先行，Host/CLI 只读查询由 13.7 接入，L2 输入 Schema 由 13.8 补齐；剩余真实 recipe/Slot、紧凑报告投影与 ToolGateway 接入待验收。验证：按需加载与旧合同重取、外部 MCP 稳定目录、截断不隐藏阻断/待审、详情复验权限、预演/自评不替代机器证据；保留 V093-T02/V09-T34 证据。
- [ ] 13.3 实现审核 recipe 必要前置复用（V093-C03）：在 M1/Compiler 内仅对同一权限域、输入 hash、规范参数、实现版本与合同相同的纯计算前置共享节点；副作用不合并、缓存不改变承诺图/Plan hash、不跳过验收。验证：共享前置输出一致、无副作用合并、缓存冷热不改 hash、无法证明相同保守执行；保留 V09-T07/T09 与 M1 证据。
- [ ] 13.4 建立完整安装与运行资源口径（V093-C04）：分别记录压缩安装包、实际安装量、增量 Pack、模型/额外运行时/下载量、全进程树内存、冷/热启动、空闲与任务资源；验证 Base 无 3D/LLM 安装并完成 A/B，完成候选减法与净收益评审，未证明净收益的候选不进入发布包；保留 V09-T03/T11/T41、V091-T10 证据。
- [x] 13.5 实现现有 Composition Scene/Layer/Track 语义目标的归属校验（13.1 子集）：在 Core 查询路径校验解析目标存在于固定 Composition 与指定 Scene scope；Cue/Component/Model 目标明确返回未支持，不猜测映射，不新增 IR 或 Schema 字段。验证：存在/缺失/错 scope/未支持测试通过，语义声明仍由 2.8 合同提供。
- [x] 13.6 实现基于当前能力目录与 CapabilityRegistry 的 L0/L1 渐进说明适配（13.2 子集）：从声明 CapabilityDescriptor 与 registry entry 生成目的/可用性、输入输出与取消摘要，固定版本/build hash 并保留 health；L2 完整 Provider Schema 由后续 13.8 补齐。验证：L0/L1、版本/hash、未安装与目录不一致测试通过，不伪造 L2。
- [x] 13.7 接入 Host 能力披露 L0/L1 接口与 CLI（13.2 子集）：新增只读 `GetCapabilityDisclosure`，复用 13.6 适配并固定版本/build hash；CLI 提供 `capability-disclosure` 查询并支持可选版本/hash；本步 L2 仍明确拒绝，后续由 13.8 补齐。验证：Host API L0/L1、版本/hash 测试通过；Host 协议版本升级为 2，无新状态或数据库写入。
- [x] 13.8 导出当前 5 个 Capability 的 L2 输入 JSON Schema（13.2 子集）：使用与实际请求结构一致的 Rust 合同生成 Schema（固定 schemars 1.2.3，MIT），覆盖 RenderSpec/Composition 等嵌套类型、ID 与 ContentHash 的字符串语义；接入 L2 披露与 Host/CLI。验证：5 个 Schema 结构测试、L2 Host 测试与全量测试通过，不维护第二份手工 Schema。
- [x] 13.9 准备 Component Pack / ModelManifest 语义声明源（13.1 子集）：定义最小 Reviewed Component Pack 语义视图、组件实例绑定与 Model 语义清单，按固定 Revision、Pack/Model 版本投影为 `SemanticTargetDeclaration`；验证 Slot/Group/Role、组件子对象/模型 part/anchor、版本/hash 绑定、未知/空/重复目标测试通过。不新增数据库或第二语义事实，未接入 Host/Compiler。

## 14. V0.9.6 基线重构与编辑状态（R4 基础）

- [x] 14.1 重构到 V0.9.6 唯一活跃基线，不保留旧版兼容链：将 Composition、Component Pack、SQLite、Host API 与前端口径收敛为当前基线单一 Schema/协议；删除 legacy 字段、逐版本迁移分支、旧协议兼容与逐版本兼容测试，历史数据仅由一次性离线迁移或备份恢复处理；同步架构约束、迁移说明与 ADR。验证：当前基线合同/全量测试通过；旧快照在运行时被拒绝或仅只读/离线迁移，不再要求逐版本运行时兼容；质量与依赖检查通过。已完成：Composition/Pack 旧版本与迁移 fixture 删除、SQLite 改为单一基线 DDL、RightsRecord 旧布尔字段移除、Host 旧/未来协议握手拒绝；340 passed / 2 ignored，fmt/clippy/架构约束/安全扫描通过；证据见 [基线重构报告](../../../reports/S1-2026-12-18-v096-baseline-refactor.md)。
- [x] 14.2 实现项目元数据、状态与生命周期：active/archived/recycled 状态、独立 metadata_version、改名、复制、从命名版本恢复、归档、移入回收站与恢复命令/用例；归档与回收站只读，在途任务按原授权继续，恢复重验权限与引用，不继承未采用草稿、授权、Job、审批、验收或交付。验证：V096-T03 的副本/归档/恢复/迁移测试通过，非法状态转换与越权拒绝。已完成：ProjectState/metadata_version CAS、NamedVersion/ProjectOrigin、fork/restore、归档只读门禁、活动任务/未知远端阻止回收、恢复引用校验、v15→v16 离线备份迁移；346 passed / 2 ignored；证据见 [项目生命周期报告](../../../reports/S1-2026-12-18-v096-project-lifecycle.md)。
- [x] 14.3 实现 EditingDraft 合同、SQLite 存储与保存回执：按工作区/项目/作者/类别/目标/base_revision 保存，draft_seq 条件写入，事务提交后返回回执；支持查询“有草稿”、恢复位置、内容/大小/权限校验与禁止可执行代码/凭据/任意路径；失败保留调用方输入。验证：V096-T01/T02 的重启恢复、双窗口冲突、磁盘满、迟到回执、事务回滚与同键重试测试通过。已完成：EditingDraft/保存回执/request_key 幂等、draft_seq CAS、载荷安全校验、草稿查询与项目摘要、个人恢复位置、SQLite v18 与 v15→v18 离线迁移；352 passed / 2 ignored；证据见 [草稿与保存回执报告](../../../reports/S1-2026-12-18-v096-drafts.md)。
- [x] 14.4 实现 CreationProposal、preview_change 与 adopt_proposal 原子采用：绑定目标、base_revision 与输入草稿序号/摘要，维护 pending/adopted/dismissed/superseded；采用在同一 UoW 复验权限/head/目标/锁/草稿序号与幂等，只创建一个 Revision、只消费匹配草稿并保留手稿。验证：V096-T02 的陈旧/锁定/事务中断/回执丢失/同键重试与仅消费匹配草稿测试通过。已完成：ProposalRecord/预览/采用幂等回执、目标范围与锁复验、pending/adopted/dismissed/superseded、原子 Revision 与草稿消费、SQLite v19 与 v15→v19 离线迁移；359 passed / 2 ignored；证据见 [候选与原子采用报告](../../../reports/S1-2026-12-18-v096-proposals.md)。
- [x] 14.5 实现 NamedVersion、项目复制/备份与保留根：命名版本只引用不可变 Revision；备份覆盖项目状态、命名版本、选定草稿与引用哈希，恢复为新项目且不继承授权/Job/审批/交付；草稿、提案、命名版本、归档/回收站项目、有效计划与交付成为 GC 保留根。验证：V096-T03/T04 的备份恢复、命名版本副本、共享引用删除与 GC 根集测试通过。已完成：复用命名版本与项目复制，新增完整历史/命名版本/选定草稿/引用哈希的项目逻辑备份、恢复新项目与 Backup 来源关系、草稿/pending 候选/交付 GC 根集、Schema v20 与 v15→v20 离线迁移；362 passed / 2 ignored；证据见 [项目备份与保留根报告](../../../reports/S1-2026-12-18-v096-backup-retention.md)。
- [ ] 14.6 实现 R4 应用用例与 Host/CLI 合同：list_projects、resume_project、save_draft、preview_change、adopt_proposal、name_revision、fork_project、set_project_state、attach_asset、list_checks、recheck；按需升级 Host API 协议并为 Tauri/CLI 映射，私有草稿/回收站/最近位置不注册为公开 MCP 工具；返回可操作的结构化错误。验证：应用用例契约、协议兼容拒绝、幂等/CAS/权限与 MCP 私有对象隔离测试通过。进展（2026-12-18）：Host API 当前协议 12；已映射 list_projects/resume_project/save_draft/list_editing_drafts/save_resume_position/get_resume_position/preview_change/adopt_proposal/dismiss_proposal/rename_project/name_revision/fork_project/restore_named_version/set_project_state/list_named_versions/get_project_origin/create_project_backup/restore_project_backup/attach_asset/detach_asset/list_project_assets/search_asset_library/set_asset_scope/revoke_asset_access/list_checks/recheck；15.2 另映射 export prepare|confirm；CLI 新增 project/draft/proposal/resume/asset/checks/export 对应命令；新增项目卡片按 actor 隔离私有草稿/恢复位置。未完成：公开 MCP 私有对象隔离（当前无公开 MCP 工具面）与 Tauri 工作台映射（15.3）；检查用例的完整详情再校验随 15.1 继续；任务保持未完成。证据见 [R4 Host/CLI 合同进展报告](../../../reports/S1-2026-12-18-v096-r4-host.md)、[素材库、项目引用与访问范围报告](../../../reports/S1-2026-12-18-v096-asset-library.md) 与 [检查快照报告](../../../reports/S1-2026-12-18-v096-checks.md)。
- [x] 14.7 实现素材库、项目引用与跨项目权限：按 asset_id/版本检索授权内容，引用校验项目权限/来源许可/用途/访问范围，同内容复用仅限授权域；项目复制与恢复保持独立引用，撤权阻止新使用，草稿/提案引用进入保留根。验证：V096-T04 的同名异内容、共享资产删除、草稿保留根、越权与撤权测试通过。已完成：素材库按项目可见范围与 asset_id/内容哈希/显示名检索；项目资产引用以 asset_id/不可变 content hash/用途显式登记，attach 校验项目可写、来源 Access/Use 许可、版本与访问范围并支持请求键幂等；项目私有资产拒绝跨项目引用且不被复制/恢复继承；detach 只移除单项目引用，其他项目引用与 Blob 保留；revoke 阻止新的草稿、候选、命令与生产使用并保留历史 Revision；fork、命名版本恢复与项目备份恢复重建独立引用；Schema v21（39 张表）与 v15 离线迁移；369 passed / 2 ignored；证据见 [素材库、项目引用与访问范围报告](../../../reports/S1-2026-12-18-v096-asset-library.md)。

## 15. R4 工作台、视频检查与导出版本

- [ ] 15.1 实现 CheckIssue/CheckSnapshot 与 list_checks/recheck：聚合校验器、分析、Policy、Job 与 Delivery 结果，记录规则集版本、输入摘要、执行/缺项范围、严重度/覆盖、稳定目标、证据、建议与定位；草稿预检单列，Revision 修改后过期重查，权限过滤与详情复验。验证：V096-T07 的计数一致、定位、过期重查、缺证据阻断与权限测试通过。进展（2026-12-18）：新增 CheckIssue/CheckSnapshot、规则集版本、输入摘要、覆盖状态（Executed/NotExecuted/Unavailable/NotApplicable/NotGenerated/Stale）、稳定目标、证据/建议、草稿预检单列、旧 Revision 过期与 recheck 当前 head 语义；聚合 Composition/资产/Policy/Job/Delivery 的只读结果，列表/计数来自同一快照；Host API 当前协议 12 新增 list_checks/recheck/revalidate_check_issue，CLI 新增 checks list|recheck|detail；详情复验按稳定 target 重新评估 Present/Resolved/Stale/TargetMissing，历史 Revision 标 Stale，缺失目标不按序号复用，actor 仅能读取自己的草稿目标；379 passed / 2 ignored。未完成：真实 analysis 结果聚合（当前 analysis scope 为 NotApplicable）、完整角色/资源权限投影、可证明无关证据的跨版本复用、UI 定位与 V096-T07 完整发布验收；任务保持未完成。证据见 [检查快照报告](../../../reports/S1-2026-12-18-v096-checks.md)。
- [x] 15.2 实现导出版本绑定与未采用内容隔离：导出等待在途提交、刷新 head/草稿并让用户确认固定 revision_id；有草稿时告警与“继续导出已采用版”，head 变化要求重选，空项目禁止成功任务，预览不登记交付，Plan 身份只含已采用内容与固定版本。验证：V096-T08 的 Plan 输入、成片对照、草稿保留与 V5 不继承验收测试通过。已完成：新增 prepare_export/confirm_export 只读导出确认用例与 ExportBinding；同一快照刷新持久 head 与 actor 个人草稿，草稿存在时必须显式继续已采用版且草稿保留；head 变化时对当前版或未见新版强制重选，明确历史版本允许按原版确认；空项目拒绝；确认/准备不写验收或导出记录；Host API 协议 12 与 CLI export prepare|confirm；生产 Plan 仍使用固定 Revision 与已采用内容，草稿变化不改变 canonical plan hash；既有新 Revision 不继承验收测试覆盖 V5 隔离。V096-T08 契约级通过，真实成片对照与完整发布验收未运行。已完成证据见 [导出版本绑定报告](../../../reports/S1-2026-12-18-v096-export-binding.md)。
- [ ] 15.3 实现 R4 四视图 Tauri 工作台与 EditorContext：创作方案/脚本分镜/动画编辑/时间轴共享同一 Revision，右侧唯一编辑面板随选区变化，同一时刻一个辅助抽屉，项目名 ▾ 打开保存与版本；稳定 ID、迟到预览隔离、切项目清理、视图切换不写 Revision；手工路径始终可用且不设 AI/手工模式开关。验证：V096-T05 的四视图、目标失效、迟到预览与纯导航不改 Revision/缓存指纹的桌面测试通过。进展（2026-12-18）：新增 `apps/workbench` 前端基础（无依赖 ESM）：`editor-context.mjs` 四视图/稳定选区/切项目清理/generation 迟到响应隔离；Host 数据适配器强制从 bridge 读取项目卡片，无数据时显示空状态，绝不回落静态示例；`i18n.mjs` 提供 zh-CN/en 完整消息键与插值；最小动态工作台壳仅使用 `textContent`，9 个 Node 测试通过；补记：新增 `tauri-bridge.mjs` 将 `list_projects`/`list_editing_drafts` 映射为真实 HostRequest JSON 信封，Host 错误转为结构化 `HostRpcError`，不猜 workspace/actor、不回落示例，13 个 Node 测试通过。未完成：真实四视图画布/右侧唯一编辑面板与辅助抽屉/桌面可访问性/前端严格类型检查与 V096-T05；任务保持未完成。补记：已新增 Tauri 2.13.1 最小 Rust 桌面壳与 `host_request`/`workbench_context` 命令、capability、桌面启动冒烟（见 [Tauri 桌面壳报告](../../../reports/S1-2026-12-18-v096-desktop-shell.md)）；证据见 [工作台前端基础报告](../../../reports/S1-2026-12-18-v096-workbench-frontend.md)。
- [ ] 15.4 实现 R4 保存/候选/检查/导出交互：项目名保存状态（保存中/已保存/草稿已存本机·未采用）、保存失败与恢复副本、未采用内容/命名版本/交付汇总、检查计数/定位/复查、导出确认与错误下一步；取消候选保留草稿，不自动修复检查问题。验证：V096-T01/T02/T07/T08 的桌面交互、故障注入、焦点/可访问性与错误文案测试通过。进展（2026-12-18）：工作台桥接新增 `list_checks`/`prepare_export`/`confirm_export` 请求映射；最小动态工作台壳可从 Host 读取当前检查快照计数/过期状态，显示未采用草稿告警并调用确认导出（继续已采用版），错误以本地化文案显示；i18n 两种语言补齐检查/导出键；Node 测试 14 passed / 0 failed；补记：新增 `revalidate_check_issue` 桥接与前端问题列表，按稳定 target 复查并显示本地化的 Present/Resolved/Stale/TargetMissing 结果，不按列表序号定位；Node 测试 15 passed / 0 failed；补记：新增 `save_draft` 桥接与动态草稿保存区，读取当前项目/actor 草稿列表，按 `expected_seq` 与幂等 request_key 保存未采用草稿，显示保存中/草稿已存本机·未采用/失败提示，失败保留本机输入；Node 测试 16 passed / 0 failed；补记：新增本机未保存恢复副本，输入时按 actor/project 隔离保存，切回项目可恢复并明确标注尚未被 Host 保存，Host 保存成功后清理，存储异常不冒充已保存草稿；Node 测试 19 passed / 0 failed；补记：新增候选区与 `preview_change`/`adopt_proposal`/`dismiss_proposal` 桥接，支持 JSON 命令输入、预览影响对象数、采用时携带 expected base/input drafts 与幂等键、取消候选保留草稿，切换项目清理候选状态；Node 测试 20 passed / 0 failed；补记：新增重渲染焦点恢复，按稳定 data-focus-key 保留语言/项目/视图/草稿/候选/检查/导出控件焦点；Node 测试 22 passed / 0 failed；补记：保存/采用期间主区 aria-busy，动态状态使用 role=status/aria-live=polite，读屏可获知保存、候选、检查与导出状态；Node 测试 24 passed / 0 failed；补记：新增 Fake DOM 工作台故障注入测试，验证 Host 保存失败时输入与恢复副本保留、重试成功清理恢复副本并刷新动态草稿列表，包含 expected_seq/base revision 请求断言；Node 测试 25 passed / 0 failed；补记：候选采用成功后从 Host 重新读取项目卡片，刷新当前 EditorContext 的 revision/序号并保留草稿列表；Node 测试 26 passed / 0 failed；补记：项目名 ▾ 菜单通过 `list_named_versions` 读取动态命名版本并显示草稿汇总/当前版本；交付汇总暂无 Host 列表合同，界面明确显示尚未接入而非假数据；Node 测试 27 passed / 0 failed；补记：新增 `list_project_acceptance_reports` Host 合同/协议 12、CLI delivery list 与前端交付汇总菜单；菜单按项目过滤并显示 AcceptanceReport 的 acceptance_id 与本地化 delivery_status；Node 测试 28 passed / 0 failed；全量 Rust 381 passed / 2 ignored；补记：导出准备/确认错误按 Host reason/code 映射到本地化下一步文案（版本变化/空项目/未采用草稿/素材撤权/检查过期/通用），Node 测试 30 passed / 0 failed；补记：检查问题复查成功后按稳定 target 将 scene/layer 映射到 EditorContext Scene/Object 选区，迟到响应按 generation 隔离；Node 测试 32 passed / 0 failed；补记：导出确认返回 export_head_changed 时自动重新读取项目卡片更新当前 Revision，并显示本地化重选版本提示；Node 测试 33 passed / 0 failed；补记：检查问题列表显示稳定 target ID 与本地化目标类型，scene/layer 复查后联动选区；项目菜单内显示当前 actor 草稿汇总，保存成功同时显示“已保存”与“草稿已存本机·未采用”；按 R4 指南/原型重构深色品牌顶栏、左侧 rail 导航、项目工具条、四视图标签、三栏工作台布局、transport、故事板与时间轴（动态 Host 数据/i18n 保留；未接入页面禁用并本地化说明）；补记：新增 revision_get 桥接，舞台/故事板/时间轴按真实 Revision Composition 的 scenes/layers 动态渲染并支持点击场景更新选区；Canvas 画布按选中场景真实 Text/Image/Rect 图层渲染预览内容；补记：新增可用的首页/我的项目页面，rail 页面按 Host 项目动态渲染最近项目/项目卡片/搜索过滤/继续编辑，不复制原型示例数据；交付历史页按 Host AcceptanceReport 动态显示当前项目验收记录/状态/空态；素材库页面按 Host search_asset_library 动态显示当前项目可见资产/可用性/访问范围并支持搜索；任务中心页按 Host ListProjectJobs 动态显示当前项目 Job 状态/计划/终态原因；素材库卡支持 attach_asset 引用到当前项目/ detach_asset 移除并幂等 request_key、引用状态与本地化反馈；设置页显示真实 workspace/actor/语言切换/隐私说明，并明确 AI 未接入不展示假配置；时间轴真实图层以及画布真实预览层可点击选择并更新稳定 object 选区，画布文本按 Composition 的真实字体大小/颜色渲染，选中真实 Text 图层后 Inspector 可编辑文本并 preview_change 生成候选、显示已采用/候选差异、采用/取消；任务中心非终态任务支持 cancel_job 取消并显示本地化 CancelOutcome 反馈；任务卡展示真实 JobKind、completed/total 节点进度、phase 与终态原因；检查问题列表展示真实 severity/message/suggestion/evidence_refs/missing_evidence 与 counts 分项；Inspector 选中文本支持读取 textarea 真实选区进行局部替换后再预演；项目名菜单接入 name_revision 保存命名版本与 restore_named_version 恢复独立副本并显示本地化结果；我的项目卡片接入 rename_project/fork_project/set_project_state（携带 metadata_version）改名、复制、归档/还原并刷新列表；项目菜单接入 create_project_backup/restore_project_backup 生成可复制 JSON 并粘贴备份恢复独立副本；Host 已有脚本草稿回填编辑区并提示旧 base_revision，支持放弃本机恢复副本；选中真实 Scene 可编辑固定时长并通过 preview_change 显示旧/新时长差异、采用/取消；导出遇到草稿时“查看草稿”关闭导出准备并将焦点移回草稿编辑区；创作方案 Inspector 显示真实 Project goal（标题/说明/FPS/画幅），动画编辑 Inspector 显示选中图层真实 opacity/transform/kind，时间轴 Inspector 显示真实 PrimarySceneTrack 放置与 tracks 的 kind/片段数/muted/locked；工作台顶栏新增真实检查计数入口与 AI 助手抽屉，抽屉显示真实选区并明确模型未接入、提供手工预演入口；我的项目支持全部/进行中/归档/回收站及有草稿的真实数据筛选；素材卡显示真实 asset_id/content_hash 版本标识并禁用不可用素材的新引用；交付历史支持当前项目/全部项目真实 AcceptanceReport 聚合并显示所属项目，记录可展开真实 job/plan/hash、goal、technical/policy/review、outputs/losses/warnings/evidence 与更新时间；任务中心可展开 get_job_result 真实 artifacts（id/kind/media_type/bytes/hash）与 import_report 标记；素材/任务/交付页显示当前项目名以区分跨项目范围；transport 按真实场景固定时长生成时间码与可拖动 playhead（更新 EditorContext.playheadMs，不重渲染抢焦点），并支持按真实 scene 顺序上一场景/下一场景导航与边界禁用；左侧面板增加真实 Composition 场景列表，点击更新稳定 scene 选区并联动故事板/画布/属性；transport 播放/暂停按真实总时长推进本地 playhead（不重渲染抢焦点，结束/切项目/销毁清理定时器）；transport 画布尺寸/比例与 canvas aspect-ratio 读取真实 revision.composition.canvas；Canvas Rect 层按真实 width/height/color/corner_radius/opacity 渲染，Text/Image 层使用真实 opacity，全部预览层应用真实 transform（x/y/scale/rotation）；动画编辑 Inspector 可编辑选中图层 opacity 并用 preview_change 显示差异/采用；动画编辑 Inspector 可编辑 x/y/scale_x/scale_y/rotation_deg 并通过 set_layer_transform 预演/差异/采用；首页/我的项目新增“新建项目”表单，通过 create_project 创建真实项目并自动进入工作台；工作台根节点支持 Escape 优先关闭项目菜单/助手抽屉并恢复触发按钮稳定焦点；首页/项目卡片显示真实 goal 标题与 updated_at_ms 更新时间；首页“最近项目”按 Host updated_at_ms 降序取前 6 个；交付详情可填写审阅备注并通过 record_acceptance_review 接受/拒绝交付，成功后按范围重新加载报告；任务中心支持全部/进行中/已成功/失败/已取消真实状态筛选；交付历史支持全部/已接受/待审阅/阻塞真实 delivery_status 筛选（当前/全部项目范围可组合）；素材库支持全部/可用/当前不可用真实 available 筛选；素材库支持全部范围/工作区共享/项目私有真实 access_scope 筛选；素材搜索/筛选后显示真实结果数量并提供清空搜索重新查询；素材引用用途可选择真实 editing/production，attach/detach 与已引用判断均使用所选 purpose；我的项目筛选后显示真实结果数量，并有搜索词时提供清空搜索；工作台顶部项目栏显示当前保存状态（保存中/已保存·未采用/保存失败/有未保存草稿）；项目私有素材卡显示真实 owner_project_id 对应的项目名；Node 测试 63 passed / 0 failed；全量 Rust 381 passed / 2 ignored。未完成：完整检查定位/复查 UI、完整键盘导航/读屏实测、更多故障注入与 V096-T01/T02/T07/T08 桌面验收；任务保持未完成。
- [ ] 15.5 实现内联 AI、选区提案与迟到结果隔离：助手与选区改写/精简/扩写/通俗化共用提案服务，保存目标/base_revision/前后差异/影响并登记 CreationProposal；改稿、切换镜头或项目后旧结果丢弃或标 stale；关闭 AI 时外部推理为零，确认内容不授予外发/付费。验证：V096-T06 的真实选区操作、迟到结果、取消保留手稿与关闭 AI 后手工导出测试通过。
- [ ] 15.6 补充 R4 的 S0/S0.5 与验收证据：在 G05 增加局部改写/找回草稿观察，在 G06 注入草稿写入失败/回执丢失/切项目竞争；在 C02/C03/C05/C06 固定草稿序号、采用 CAS、引用保留、导出版本与 AI 作用范围；补齐 V096-T01～T08 的 fixture、设备、输入输出与审阅记录。验证：S0/S0.5 补充证据可复现，V096-T01～T08 全部 blocking 通过且证据归档。
