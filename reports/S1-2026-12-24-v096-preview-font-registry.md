# 预览字体注册表（desktop preview font registry）

日期：2026-12-24

## 实现

- `apps/desktop/src-tauri/src/host_proxy.rs`
  - 新增显式字体注册表：
    - 默认：`<workspace>/.autov/font-registry.json`
    - 覆盖：环境变量 `AUTOV_FONT_REGISTRY` 指向 JSON 文件
  - JSON 数组：`[{"family":"...","path":"..."}]`
    - 相对 path 相对于 registry JSON 自身目录解析
    - 空 family/path 跳过；不存在/非文件的 path 在解析时跳过
    - 最多 64 项
    - 无效 JSON 忽略并打印 stderr warning，不阻塞启动
  - registry 同名 family 覆盖内置 4 项（Microsoft YaHei / Noto Sans SC / Segoe UI / Arial）；不存在时仍内置 fallback
  - 仍保留 `AUTOV_FONT_PATH` + `AUTOV_FONT_FAMILY` 作为最后覆盖
  - sha256/path 仍通过既有 `font_resource` 计算后写 `WorkbenchContext.fonts`
  - 新增 `#[cfg(test)]` 单测：相对路径解析、空项/缺失文件过滤、family 覆盖唯一、保留 builtin

## 验证

- Rust `cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml --release --target x86_64-pc-windows-msvc host_proxy::tests`：**1 passed / 0 failed**（另有 2 filtered）
- desktop release build **4m57s**
- zip **26,241,306 bytes** SHA-256 `7921f404ad6ba9162a3ae3d8999b4b3f75a9dfec73efec3daf93ac1734602ed9`
- 真机（demo）写入 `.autov/font-registry.json`：
  - `[{"family":"Preview Registry Test","path":"fonts/preview-registry-test.ttf"}]`
  - 重启新包后 `workbench_context.fonts` = **5 项**，第一项 `Preview Registry Test`，path 解析为 workspace 绝对路径，sha 前缀 `edfbd22a3d`（与 arial 相同 → 真实 sha 计算）
  - 原有 4 个内置字体仍在
  - 删除 registry 与测试字体副本并重启后回 4 个内置字体
- 该真机验证覆盖 workspace 默认 registry + 相对路径；`AUTOV_FONT_REGISTRY` 环境变量与 `AUTOV_FONT_PATH` 走同一读函数但未单独 live 验证

## 仍未完成

- 视觉 gate 仍 blocked（1d06132 gate3：9 regressions）
- 0-layer scene 的 timeline 真实帧、animation/storyboard 的 playhead 映射
- 真实 Host `execute_content_gc` 需受信本地审批 channel；GC 恢复以删除 blob 模拟
- axe 0 violations / 174 incomplete，人工键盘读屏未完整验收
