# 真实桌面前预览字体注入（修复审查 P1：previewFonts dead path）

日期：2026-12-24

## 问题

WorkBuddy 的 `180c9db` 已实现 preview_frame Host/bridge/controller，但 `createWorkbench` 的 `previewFonts` 默认是 `[]`，bootstrap 未注入字体，真实 Tauri 会话永远 `reason:"fonts"` 回退近似预览；预览帧只在注入字体的测试中可用。

## 修复

### Tauri desktop 字体来源（apps/desktop/src-tauri/src/host_proxy.rs）

- `DesktopState` 启动时解析 `preview_fonts` 并注入 `WorkbenchContext.fonts`。
- 有限系统字体 allowlist（`WINDIR\Fonts`）：
  - Microsoft YaHei → msyh.ttc
  - Noto Sans SC → NotoSansSC-VF.ttf
  - Segoe UI → segoeui.ttf
  - Arial → arial.ttf
- 可选覆盖：`AUTOV_FONT_PATH` + `AUTOV_FONT_FAMILY`（缺省 family `Noto Sans SC`）。只有存在文件才收录。
- 通过既有 `autov_app::files::font_resource` 计算 sha256；若读/哈希失败则跳过，不阻塞 bootstrap。
- `WorkbenchContext` 增加 `fonts: Vec<FontResource>`，`workbench_context` 返回缓存好的列表。

### 前端 bootstrap 接线（apps/workbench/src/app.mjs）

- 导出 `workbenchPreviewFonts(context)`：只有数组时才返回，否则空数组。
- 真正 bootstrap 路径：`createWorkbench({... previewFonts: workbenchPreviewFonts(context)})`。
- 测试新增 `workbenchPreviewFonts` 映射断言。

## 验证

- Node：**276 passed / 0 failed**（新增 1 个 helper 测试）
- `cargo fmt --all -- --check` 通过
- 全量重建（因为 WorkBuddy 只构建了 desktop / protocol 20 host 无法握手）：
  - `cargo build --release -p autov-app --bins`：14m39s
  - `cargo build --manifest-path apps/desktop/src-tauri/Cargo.toml --release`：4m36s
  - package：zip **26,224,921 bytes**，SHA-256 `5022a3560d81f00732eaf7ca4d9b042c05e48b768e4f1fe2bdeeaa2749d660e6`
  - 警告：0

## 真机（T:\ws，新的 protocol 21 host + desktop）

- `workbench_context.fonts` 实际返回 4 项，带真实 sha256/path：
  - Microsoft YaHei hash d79c55e6…
  - Noto Sans SC 76314658…
  - Segoe UI 704eada1…
  - Arial edfbd22a…
- 试 T03 项目（先前 apply 的 scene 没有 primary placement）直接 preview_frame 返回：
  - `missing_input: production requires at least one placed scene with a positive duration`
  - 因而舞台保持近似预览是正确降级；不是字体错误
- 在有效项目 `r4-remove-scene-undo-acceptance`（head rev-c2ec…25）：
  - 选择不在 ordered_refs 的场景“导出前二次改稿” → 中性 approx（合理，无 derivable start）
  - 选择 placement 内的“新文本” → 状态 `正在生成真实帧…`（loading）
  - 约 2.5s 后变为 `data-preview-source="frame"` + “真实渲染帧”
  - `img.stage-frame`：naturalWidth=1280 / naturalHeight=720
  - src `http://autov-media.localhost/4cc8571014251c98dd4b9c6c5702d5566742490e8e2ebf52ac7e8cf27938018d`
  - alt `所选镜头的真实渲染帧`
- preview 前后 project head 仍 **rev-c2ec35622c31-25** / aggregate **25**（不改项目事实）
- 截图：`reports/evidence/2026-12-24-v096-preview-fonts-live.png`

## 仍遗留（下一步）

1. stage 的真实帧仍是所选镜头起始帧，不随 playhead 变化（纯真实帧预览语义仍不完整）。
2. timeout/reset 未取消 preview job；controller retry 未接 UI。
3. 字体 allowlist 仅 4 个系统字体 + env 覆盖，不是通用注册表；不可用 family 仍回退。
4. 官方 Tauri 视觉基线未重拍；新 UI + 真帧需要再跑 gate/axe；main 尚未更新到 180c9db 后续修复。

## 后续：#2/#3 的语义/取消/重试

见 [preview cancel/retry](S1-2026-12-24-v096-preview-cancel-retry.md)：真实帧暂标为“镜头起始”（未实现 playhead->frame 映射前不误导）；controller 在 reset/过期/超时/异常时 best-effort cancelJob；stage 对 timeout/failed 显示“重试真实帧”。
