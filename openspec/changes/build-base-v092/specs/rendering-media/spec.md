# Spec Delta

## Purpose

定义 Base 从 Composition Revision 到真实成片的编译、二维/2.5D 渲染、媒体处理、预览与缓存行为，使精确帧、音画同步和局部失效成为可验证输出。

## ADDED Requirements

### Requirement: 纯编译与唯一执行图
Compiler SHALL 仅以当前 Revision、已采用资产、能力快照、Policy 约束和审核 recipe 为输入进行纯计算，输出带类型端口、绑定、审批边界与缺口的不可变 MediaGraph；编译 MUST NOT 启动软件、模型或网络，MUST 拒绝循环、超限展开、类型/特性不符与未批准转换，缺输入返回 missing_inputs。

#### Scenario: 循环或超限展开
- **GIVEN** 一个构造出循环或超过节点/深度限制的 recipe 输入
- **WHEN** 编译器展开图
- **THEN** 编译失败并返回结构化缺口或 planning_limit_reached
- **AND** 不调用 Provider、不启动 Job、不写入项目

#### Scenario: 类型不兼容不静默转换
- **GIVEN** 一个 3D Provider 输出不透明 H.264 而下游端口需要透明帧
- **WHEN** 编译器检查端口
- **THEN** 该连接被判为不兼容或要求已验证的转换方案
- **AND** 不把截图或编码视频当作模型或透明端口

### Requirement: 精确帧时间合同
帧与裁剪 MUST 使用整数帧序号、有理 fps 与半开区间 `[start,end)`；输出 CFR 的采样时刻与首末帧 MUST 按统一公式从绝对时间计算，整片从零起算，禁止逐段独立舍入后累加；源 VFR MUST 按有效展示 PTS 映射，保留源时基/PTS，负时间、空段与溢出必须拒绝。

#### Scenario: 半开区间只计算一次舍入
- **GIVEN** 源为 VFR、目标为 30000/1001 fps，裁剪区间跨多个片段
- **WHEN** 系统计算输出帧序列
- **THEN** 帧号、帧数与首末边界与登记的时间 oracle 完全一致
- **AND** 不出现由分段浮点舍入造成的额外帧或丢帧

#### Scenario: StreamCopy 边界不满足精确合同
- **GIVEN** 用户请求只重编码关键帧边界即可完成的快速裁剪
- **WHEN** 该操作的输出帧边界与请求不一致
- **THEN** 系统明确标为近似模式或切换已批准重编码
- **AND** 不把近似结果宣称精确到帧

#### Scenario: SmartCut 未启用或未通过
- **GIVEN** SmartCut 尚未实现或被禁用
- **WHEN** 用户执行精确裁剪与拼接
- **THEN** 系统使用已批准的精确重编码路径并通过时间 oracle
- **AND** 不把 SmartCut 作为精确裁剪或 Base 发布的前提

### Requirement: 音频与合成时间对齐
音频 MUST 使用目标采样率的样本格从绝对时刻计算起止，重采样、编码延迟与填充、mux 时间戳 MUST 单独校验；旁白、原片音轨、BGM、音量包络、字幕、转场、Alpha 与安全区 SHALL 由统一合成与媒体管线处理，最终输出必须通过音画同步与媒体技术检查。

#### Scenario: 音频脉冲与画面事件对齐
- **GIVEN** 固定 fixture 在相同时间基包含闪光与音频脉冲
- **WHEN** 输出成片被解码并分析
- **THEN** 音画同步偏差落入已冻结阈值
- **AND** 帧边界仍通过精确帧 oracle 检验，不被同步容差放宽

#### Scenario: 编码延迟未补偿
- **GIVEN** 一次音频编码引入已知 delay/padding
- **WHEN** 系统生成 mux 输出
- **THEN** 系统按样本与时间戳补偿并记录实际参数
- **AND** 未补偿的输出被验收判为失败

### Requirement: 唯一主二维渲染能力
Base SHALL 经 S0 同规格对照后选择一个主 2D Renderer，并以相同 RenderSpec 语义完成中文文字 shaping/回退/换行、图形、图片、视频、变换、Alpha 与关键帧动画；2.5D MUST 复用该 Renderer，预览与最终生产 MUST 使用同一求值语义，Tauri WebView MUST NOT 充当最终渲染器。

#### Scenario: 缺字体可解释降级
- **GIVEN** 场景使用一个未安装字体并包含中文与标点
- **WHEN** 渲染器排版并生成预览
- **THEN** 画面按登记的回退规则显示，界面标注字体替代与缺失
- **AND** 字体版本与失败/替代结果进入诊断

#### Scenario: 2.5D 不虚称为真实 3D
- **GIVEN** 一个等距板卡组件请求渲染
- **WHEN** 编译与输出完成
- **THEN** RenderSpec 与样片标记为 2.5D 示意且由主 2D Renderer 产生
- **AND** 不调用或记入任何真实 3D 门禁

### Requirement: 预览同源与近似标识
交互预览与最终生产 SHALL 共享 IR、时间解析和渲染语义；预览可使用低分辨率或 Proxy，但 MUST NOT 跳过关键动画、字幕或取景。快速 UI 近似 MUST 明确标识且可切换到实际渲染帧，最终预览必须使用当前选定的主 Renderer。

#### Scenario: 近似预览被误用于交付
- **GIVEN** 用户看到的是 UI 近似预览
- **WHEN** 用户请求导出正式成片
- **THEN** 系统仍以最终渲染链路生成交付物
- **AND** 交付清单不把近似预览当作已渲染证据

### Requirement: 保守依赖与段级缓存
缓存键 MUST 基于执行前声明的依赖构造，至少包含资产哈希、规范化 RenderSpec/ShotSpec、组件/模板/字体/模型哈希、Provider/适配器/构建与输出合同、已验证上游哈希；观察依赖只作审计且不得倒推缓存键；未声明依赖、权限或合同变化必须使相关缓存失效，不得跨后端或跨生成配方误用。

#### Scenario: 局部修改只复用独立段
- **GIVEN** 两个互不依赖场景已渲染且当前缓存有效
- **WHEN** 用户只修改其中一个场景的参数
- **THEN** 未修改且依赖未变的段可复用
- **AND** 被修改场景、相邻合成与最终编码按依赖重新执行

#### Scenario: Provider 版本变化使缓存失效
- **GIVEN** 一段渲染缓存由旧版本 Provider 生成
- **WHEN** Provider 构建或适配器哈希变化后再次生产
- **THEN** 该段的缓存键不同，旧缓存不被命中
- **AND** 命中或未命中结果写入 ExecutionRecord 而不改变 Plan hash
