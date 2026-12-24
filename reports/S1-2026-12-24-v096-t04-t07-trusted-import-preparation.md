# V096-T04/T07 受信本地资产导入准备（2026-12-24）

## 状态

- 已准备隔离 `T:\ws` Host/desktop：Host **20132** / desktop **26124**
- 已生成合成 PNG fixture（无第三方版权内容，供 T04/T07 验收）：
  - `reports/evidence/2026-12-24-v096-t04-t07/trusted-import-fixture.png`
  - 160×90，600 bytes，SHA-256 `CEC48BA26959F7C76DD35D10603FEE185612A4A29C8B4E433122F42CD117EC99`
- **未执行导入授权确认**：`autov-approve import-file` 是受信本地审批通道，需要用户在自己的交互式终端看到 scope 后输入 `CONFIRM`；Agent 不能代签访问/使用权利确认。

## 用户需要执行的唯一命令（交互式终端）

在 PowerShell 中运行：

```powershell
& 'E:\projects\autov\dist\autov-0.1.0-x86_64-pc-windows-msvc\bin\autov-approve.exe' --workspace 'T:\ws' import-file --path 'E:\projects\autov\reports\evidence\2026-12-24-v096-t04-t07\trusted-import-fixture.png' --purpose import_for_editing --max-bytes 1048576 --declarant 'lead synthetic fixture (no third-party content)'
```

- 屏幕会显示 Local file / Purpose / Maximum bytes / Declarant
- 提示 `Type CONFIRM to confirm access/use rights for this local file and purpose:` 时输入 **CONFIRM** 回车
- 不要通过管道/重定向运行（stdout 必须为终端，否则会拒绝 `approval requires an interactive terminal`）
- 成功后会打印 `Import plan: <plan-id>` 与 Plan hash；把 **Import plan id** 告诉我即可（本环境会继续）

## 我已核对 / 准备

- `autov-approve --help` 可用：import-file 参数为 `--path --purpose --max-bytes --declarant [--acquired-at-ms] [--dataset-spec]`
- `import_file` 实现先显示 scope → `CONFIRM` → `CreateLocalImportPlan` → 返回 Plan，不直接执行导入 Job
- fixture 是本轮用 Pillow 生成的抽象几何图像（无外部素材/字体文本），600 bytes
- Host 是唯一当前 T:\ws 实例；未修改 demo workspace
- 确认后还需：`autov start --plan <plan> --actor local-user --key <key>` → `autov import report <job-id>` → 把 asset 归入 test project；随后才能跑 T04 的共享/撤权与 T07 的检查定位路径。

## 未完成

- 用户 CONFIRM 之前的导入计划、真实资产、检查 issue、缩略图 live 验证都未发生
- T04 / T07 保持部分证据；**15.4 仍未勾选**
- agent 不将合成 fixture 的“权利确认”冒充用户事实确认
