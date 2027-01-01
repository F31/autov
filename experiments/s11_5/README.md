# 11.5 ScenarioKit 内容验证 Harness

对应 `build-base-v092#11.5`。它验证 `packs/base-v092` 的三套正式内容，不新增 Base 运行时/依赖。

## 前置

- 当前 `target/release/autov*.exe` + 锁定 FFmpeg 8.1.3 LGPL。
- Windows 字体 `C:\Windows\Fonts\NotoSansSC-VF.ttf`（Noto Sans SC，OFL；不随包）。
- 交互批准辅助使用 `target/` 中 node-pty（G05 已安装）：

  ```powershell
  npm install --prefix target\g05-pty node-pty@1.1.0
  ```

## 运行

```powershell
$ffdir='C:\Users\32791\AppData\Local\Microsoft\WinGet\Packages\BtbN.FFmpeg.LGPL.Shared.8.1_Microsoft.Winget.Source_8wekyb3d8bbwe\ffmpeg-n8.1.3-27-g8dca1586f4-win64-lgpl-shared-8.1\bin'
node experiments\s11_5\verify-scenario-kits.mjs `
  --run-id 20270101-kits5 `
  --workspace target\s11_5-kits-20270101-kits5 `
  --out reports\S1-2027-01-01-v096-scenario-kits-11.5-evidence.json `
  --autov target\release\autov.exe --approve target\release\autov-approve.exe `
  --mcp target\release\autov-mcp.exe --worker target\release\autov-worker.exe `
  --core-host target\release\autov-core-host.exe `
  --ffmpeg "$ffdir\ffmpeg.exe" --ffprobe "$ffdir\ffprobe.exe" `
  --font-family 'Noto Sans SC' --font-path 'C:\Windows\Fonts\NotoSansSC-VF.ttf' `
  --node-pty target\g05-pty\node_modules\node-pty
```

脚本会：

1. 显式启动并持有隔离 workspace 的 Core Host（`AUTOV_NO_AUTOSTART=1`，结束时按 PID 清理）。
2. 用真实 `autov-approve` PTY 注册组件包、三套 Recipe、Reviewed Knowledge/检查规则、三份 Enabled HostSkill。
3. 为三套各创建 Project，MCP `plan_recipe` → adopt → 真实 Worker/Skia 渲染；同一 Revision 上用 `autov apply` 的 `set_component_slot` 修改文本/数值 Slot → 新 Revision 重渲染并比较 hash。
4. 对课程 kit 用真实 `examples/golden-b/lesson.mp4` 执行 MediaOp Cut（1500–4300ms，`reencode_exact`、保留音频）与 MediaOp Subtitle（字体 Noto 14px、作者字幕重定时），输出真实切片样片。
5. 将基线/修改样片及课程源/SRT 素材按固定 actor/key 导入为资产（rights declared），写入 kit manifest 的 examples，最后真实注册三套 ready ScenarioKit。
6. 写 `reports/...11.5-evidence.json`；失败时也写 failure。

## 固定 asset id

示例导入使用固定 actor `scenario-kit-example`、固定幂等键与 `--acquired-at-ms`；在多个 fresh workspace 中实测 asset id 稳定，便于 kit manifest 直接引用示例资产。真实 content hash 仍由实际文件计算。

## 边界

- 三套来源/示意审阅是构建代理自审；独立专家/真实客户与课程素材未完成，不冒充通过。
- 课程真实样片是 MediaOp Cut/Subtitle 工件；9.5 已由 [Golden B 关闭报告](../../reports/S1-2027-01-01-v096-analysis-9.5-golden-b-closure.md) 关闭，12.1 的 Production SourceClip/音频合同仍未完成。
- 内容/样片/字体/模型均不改变 Base 硬依赖；node-pty 只在 target。
