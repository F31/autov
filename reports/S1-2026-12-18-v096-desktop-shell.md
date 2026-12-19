# V0.9.6 任务 8.1/15.3 进展：Tauri 2 最小桌面壳与受控 Host 代理

> 日期：2026-12-18（UTC+08:00）
> 任务：`build-base-v092` 8.1 / 15.3 的桌面壳基础，保持未完成。
> 结论：新增可编译、可启动的 Tauri 2.13.1 桌面壳（独立 crate `autov-desktop`），只暴露 `host_request` 与 `workbench_context` 两个命令；通过现有 `autov_app::host_connect::connect_or_start` 连接/拉起唯一 Core Host，不直接访问 SQLite、Blob、Shell、任意路径或网络。debug 构建成功并启动后持续运行 5 秒，随后由冒烟脚本终止。未完成安装器、release 桌面打包、代码签名、真实交互验收与 V096-T05。

## 实现

- `apps/desktop/src-tauri/Cargo.toml`：独立 Tauri 2 crate，固定 `tauri = "=2.13.1"`、`tauri-build = "=2.8.1"`、`serde = "=1.0.230"`、`serde_json = "=1.0.157"`，依赖现有 `autov-app`/`autov-contracts`/`autov-kernel`；拥有独立 `Cargo.lock`（440 个包）。
- `apps/desktop/src-tauri/tauri.conf.json`：`frontendDist = ../../workbench`，单主窗口，`withGlobalTauri=true`，CSP `default-src 'self'`（仅允许 self 脚本与 style/img 安全项）。
- `capabilities/default.json`：只授予主窗口 `core:default`，没有 shell、filesystem、dialog、http 等插件权限；业务命令仅是 `host_request` 与 `workbench_context`。
- `src/host_proxy.rs`：
  - `DesktopState` 从进程启动环境读取工作区（`AUTOV_WORKSPACE`，否则 cwd），不接受 webview 传来的路径参数；
  - actor 来自 `AUTOV_ACTOR`（缺省 `local-user`，空字符串拒绝）；workspace_id 使用 `WorkspaceId::default_workspace()`；
  - `workbench_context` 返回 workspace_id/actor_id 给前端 bootstrap；
  - `host_request` 将强类型 `HostRequest` 交给现有 `HostClient::request`，返回强类型 `HostResponse`；传输失败返回结构化错误字符串，不绕过 HostService。
  - 桌面进程本身不打开 SQLite/Blob；单写 Host 由既有 `connect_or_start` 连接或拉起，因此仍保持唯一写者。
- `build.rs` 调用 `tauri_build::build()`；`icons/icon.ico` 为最小 32x32 应用图标。
- `apps/workbench/src/app.mjs` bootstrap 改为异步：优先 `window.__AUTOV_HOST__`，否则通过 `__TAURI_INTERNALS__.invoke("workbench_context")` 获取 workspace/actor 后创建 Tauri bridge；无 bridge 时进入本地化 hostMissing。
- `.gitignore` 忽略 Tauri 生成的 `src-tauri/gen/` schema 缓存。

## 验证

| 检查 | 结果 |
|---|---|
| `cargo build --manifest-path apps/desktop/src-tauri/Cargo.toml -j 1` | 通过；生成 `target/debug/autov-desktop.exe`（25,235,968 字节） |
| `cargo fmt --manifest-path ... -- --check` | 通过 |
| `cargo clippy --manifest-path ... -- -D warnings` | 通过 |
| `cargo build --manifest-path ... --release --target x86_64-pc-windows-msvc -j 1` | 通过（34m08s）；生成 `target/x86_64-pc-windows-msvc/release/autov-desktop.exe`（18,504,192 字节） |
| 前端 Node 测试（Tauri bootstrap 修改后） | 15 passed / 0 failed（既有桥接/上下文/i18n/检查复查测试） |
| 桌面启动冒烟 | 设置 `AUTOV_WORKSPACE` 临时目录、`AUTOV_ACTOR=smoke-user`、`AUTOV_NO_AUTOSTART=1`，启动 `autov-desktop.exe`；5 秒后进程仍运行（`EXITED=False`），随后由脚本终止并清理临时目录 |
| release 桌面启动冒烟 | 同上环境启动 `target/x86_64-pc-windows-msvc/release/autov-desktop.exe`；5 秒后仍运行，随后终止并清理临时目录 |
| 真实窗口内容检查（2026-12-19） | 启动临时工作区 Host 与桌面 release 后尝试通过 CUA 读取 Autov 窗口；`getApp` 的应用访问审批超时（`APP_ACCESS_TIMED_OUT`），按规则未重试；已停止自己启动的 Host/桌面进程并清理临时目录。真实窗口内容/四视图仍未被自动化验证。 |
| 声明式权限 | 仅 `core:default`；未授予 shell/fs/dialog/network 插件 |

## 未完成与边界

- 未运行真实 GUI 交互（四视图画布、右侧唯一编辑面板、辅助抽屉、窗口焦点/键盘可访问性）；未执行 V096-T05 桌面验收。
- Tauri release 构建已通过；未完成 Windows 安装器/打包（bundle 仍 `active=false`）、代码签名、升级/回滚。
- 未把 `autov-desktop.exe` 加入现有 `dist/` Core/CLI 部署包或 release workflow；发布包仍需补桌面组件、桌面依赖 SBOM/许可审计与 release 验证。
- Tauri 独立 `Cargo.lock` 已有独立审计：`cargo audit --file apps/desktop/src-tauri/Cargo.lock` 扫描 440 个包为 **0 漏洞**；桌面 SBOM 已生成到 `reports/sbom-desktop.cdx.json`。2026-12-19 项目所有者明确要求将 `MPL-2.0` 加入全局 `allowed_licenses`；根与桌面供应链检查均已通过（根 129 packages、桌面 440 packages，SBOM current、许可允许）。桌面壳纳入发布 zip 的许可阻塞已解除，但桌面打包/安装器与 MPL 许可文本/NOTICE/源码说明仍待补齐。
- 许可评审包见 `docs/security/license-review-desktop-mpl.md`：4 个 CSS 解析包经 `tauri-build` → `tauri-utils/build-2` → `dom_query` 属于构建期工具链；`option-ext` 经 `tauri → dirs → dirs-sys` 属于运行期依赖。已记录 Tauri feature 开关无法移除全部 MPL 依赖及旧版本探测结果；当前策略已由项目所有者批准全局允许 `MPL-2.0`。
- 额外探测 `tauri` 2.0.0、2.4.1、2.8.0 的依赖图仍解析到 `cssparser/cssparser-macros/dtoa-short/option-ext/selectors` 等 MPL 包；降级不是已验证的规避方案。
- 仍缺保存状态/恢复副本、候选交互、完整检查定位/复查 UI、故障注入与桌面可访问性。
