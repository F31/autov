# S0 实验工作区

本目录只承载 [V0.9.2 设计方案](../docs/多场景动画视频工具_V0.9.2完整技术设计方案.md) 中 **Base S0 证伪实验** 的隔离 Harness、fixture、脚本与证据。

它不是正式 Runtime、正式 Job 执行器、项目数据库或第二套创作事实。实验代码不得被生产应用（`apps/`、`kernel/`、`contracts/`、`components/`、`providers/`、`adapters/`、`storage/`）引用，生产线也不得依赖本目录的包、数据库、脚本或本地路径。

## Base S0 范围

| 实验 | 主题 | 任务 |
|---|---|---|
| G01 | 主 2D Renderer 候选对照与中文/帧/Alpha 门槛 | `build-base-v092#1.2` |
| G02 | 媒体 fixture、精确帧/音频 oracle | `build-base-v092#1.3` |
| G03 | 文档导入保真、损失报告与安全 | `build-base-v092#1.4` |
| G05 | 一次性 AI 价值 Harness | `build-base-v092#1.5` |
| G06 | 可靠执行与故障注入夹具 | `build-base-v092#1.6` |
| GLink | 授权直链安全与失败语义 | `build-base-v092#1.7` |

G04 语音属于 Speech S，G3D-Core 属于 Technical 3D Pack D 的独立尖刺；它们不进入 Base 门禁。Agent Runtime 选型预备实验对应任务 1.8，沿用本 Harness 的证据规则。

## 强制规则

1. **先登记后测试**：任何实验运行前必须先在 `plans/<ID>.md` 登记样本、指标、阈值和淘汰条件；运行后不得为了通过而修改阈值或验收分类。需要调整时先记录修订理由与影响。
2. **证据统一**：每个实验结果使用 [实验报告模板](templates/experiment-report.md)，记录 fixture/hash、环境、命令、结果、失败、许可/安全和实际产物。
3. **不伪造证据**：`passed` 只能来自真实运行；未运行时必须是 `not_run`。Mock、Stub、预录素材、静态截图或预制成片不能替代真实媒体/设备/端到端证据。
4. **失败保留**：失败候选、失败样本、未测项与环境限制必须保留；不能只统计成功路径。
5. **隔离**：实验代码使用独立 Cargo workspace，生产应用不得引用；实验 SQLite 只作为测试夹具，不保存正式项目事实。
6. **最小权限**：测试不得接触未授权真实数据；网络、密钥和外部服务使用隔离配置，按开发规范的授权边界执行。
7. **不预承诺**：未通过实验的候选不得成为默认实现；未运行项不得进入发布清单。

## 状态

允许状态：`not_run`、`in_progress`、`passed`、`failed`、`blocked`。状态与证据以 `registry.yaml` 和 `reports/` 为准；完成 Base S0 仍需任务 1.9 汇总审查。

## 目录

```text
experiments/
├── Cargo.toml              # 实验专用 workspace，不属于生产 workspace
├── registry.yaml           # 实验索引、任务关联与状态
├── plans/                  # 各实验预登记的样本、指标、阈值与淘汰条件
├── templates/              # 实验报告模板
├── tools/                  # 实验隔离等自动化检查
├── reports/                # 实际实验报告与证据
├── g01/                    # G01 Renderer 候选 spike 与样本规格
├── g02_media/              # G02 时间/音频 oracle 初始切片
├── g03_docs/               # G03 合成文档样例与安全/损失分析
├── g06_reliability/        # G06 UoW/CAS、Host 锁与 lease 围栏切片
└── g_link/                 # GLink 隔离直链安全夹具
```

## 检查命令

```powershell
cargo test --manifest-path experiments/Cargo.toml
node experiments/tools/check-boundary.mjs
```

`cargo test` 只证明实验代码的自动化测试结果，不自动等价于实验通过。实验通过仍需对应的真实运行证据和阈值比对。

## 新增实验代码

- 每个实验独立 crate 或独立目录，不共享正式领域类型作为依赖，直到相应契约经 S0.5 冻结并在生产 crate 中重新实现/评审。
- 采用简单、类型化、可测试的实现；只为真实变化点引入 Ports/Adapters、Repository、Strategy、State 等模式，禁止为了模式而堆叠抽象。
- 每个实验包必须说明依赖、版本、许可证与用途；新增依赖要符合开发规范和编码质量标准。
