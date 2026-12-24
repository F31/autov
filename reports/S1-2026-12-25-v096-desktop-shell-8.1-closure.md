# 8.1 Tauri 桌面壳 closure（2026-12-25）

## 结论

8.1 的验证条件已满足：Tauri 2 桌面壳、受控 IPC 代理、最小 capability 与 R4 工作台信息架构均已实现并经真实 GUI/验收证据覆盖；可勾选 8.1。

## 条件对应

- **Tauri 2 桌面壳/受控 IPC/最小 capability**
  - `apps/desktop/src-tauri` Tauri 2.13.1 最小壳
  - `host_request` / `workbench_context` 经既有 HostClient 到唯一 Core Host；不直接读 SQLite/Blob/Shell/任意路径
  - capability 仅 `core:default`
  - 报告 `reports/S1-2026-12-18-v096-desktop-shell.md`
- **R4 项目工作台信息架构 + 真实 GUI 交互**
  - 创作方案/脚本分镜/动画编辑/时间轴 + 素材、预览、检查、任务、交付、设置
  - 15.3、15.4 已勾选；V096-T01–T08 全部通过；`reports/S1-2026-12-21-v096-r4-acceptance-status.md`
  - 真实 GUI 证据覆盖：保存草稿/恢复、候选/preview_change/adopt、v25→v26→v27→v28、真实预览帧与 FFmpeg 渲染
- **单一 Core Host / 稳定 ID 联动**
  - Host lock/CAS/单写合同与桌面 IPC 证据（desktop-shell 报告及 T04/T05/T06 验收）
  - 视图/选区/播放头共享同一 EditorContext，选区稳定 ID；T05 全矩阵通过
- **桌面壳可发布装载**
  - 二进制部署包 7 个二进制、manifest 14 文件/15 校验和；解压包桌面进程启动冒烟通过
  - 报告 `reports/S1-2026-12-18-v096-binary-release-package.md`

## 范围说明

- 本 closure 不宣称 Windows MSI/EXE 图形安装器、代码签名、升级/回滚与 H0 设备安装验收通过；这些属于 12.3/12.7 等发布任务，不改变 8.1 的验证条件。
- 完整人工读屏/逐控件核对仍未执行（后续质量增强）。

## 结果

- tasks 8.1 `[ ] → [x]`
- 6.6 仍因未实现缓存 key/依赖/段缓存而保持未勾
