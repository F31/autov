# S1 证据：Rust 代码质量门禁

> 日期：2026-12-17（UTC+08:00）  
> 范围：S1 任务 3.7 的 Rust 格式化、Clippy、类型检查、测试、警告阻断、生产路径 unwrap/expect/panic/unsafe 审计与质量例外登记。  
> 结论：质量 workflow 已接入；本地完成了格式、Lint、类型、警告和测试失败注入验证，生产 Rust 质量审计与自检通过。任务 3.7 已按本地可验证项勾选；GitHub 托管 runner 未在本机执行。

## 实现

- **CI workflow**
  - 新增 [quality.yml](../.github/workflows/quality.yml)，在 Windows runner 上执行：
    - 固定 Rust 1.100.1，安装 `rustfmt` 与 `clippy`；
    - Node 22；
    - 记录 `rustc --version`、`cargo --version`、`node --version`；
    - `cargo fmt --all -- --check`；
    - `cargo clippy --locked --workspace --all-targets -- -D warnings`；
    - `cargo check --locked --workspace --all-targets`；
    - `cargo test --locked --workspace -- --test-threads=1`；
    - 生产 Rust 质量审计自检与实际审计。
  - 工具链由 [rust-toolchain.toml](../rust-toolchain.toml) 固定，依赖版本由 `Cargo.lock` 与 `--locked` 固定。
  - `cargo clippy -- -D warnings` 同时阻断 Lint 警告与 rustc 警告。
- **生产路径审计**
  - 新增 [check-rust-quality.mjs](../tests/quality/check-rust-quality.mjs)：
    - 去除注释、字符串与 `#[cfg(test)]`/`#[test]` 测试项后再扫描；
    - 禁止生产路径无依据的 `unwrap`、`expect`、`panic!`、`unreachable!`、`todo!`、`unimplemented!`；
    - 禁止 crate/module 级 `allow`；
    - 局部 `#[allow]` 必须在质量例外中登记；
    - 每个 `unsafe` 必须有相邻的 `SAFETY:` 不变量注释；
    - 每个含生产 `unsafe` 的文件必须在例外登记中给出安全测试；
    - 检测未审计的 async/await；
    - 检查线程 spawn 的 join 路径、子进程 wait/kill 路径、`mem::forget`/`Box::leak`/`detach`；
    - 自检覆盖违规与安全 fixture。
  - 新增 [quality-exceptions.json](../docs/development/quality-exceptions.json)，当前登记：
    - 1 个局部 `clippy::too_many_arguments` 例外；
    - 3 个生产 `unsafe` 文件及其安全测试；
    - 1 个有意 detach Core Host 子进程的例外，附原因、负责人与评审日期。
- **README**
  - 在“构建与检查”中加入生产 Rust 质量审计命令，并链接 quality workflow 与例外登记。

## 注入验证

以下临时 probe 文件在验证后均已删除，未进入提交：

- **格式失败**：临时加入未格式化测试函数，`cargo fmt --all -- --check` 返回失败。
- **Lint 失败**：临时注入 `enabled == true`，`cargo clippy ... -- -D warnings` 以 `clippy::bool_comparison` 失败。
- **类型失败**：临时注入 `let _: u32 = "not a number"`，`cargo check` 以 `E0308` 失败。
- **警告失败**：临时注入未使用变量，`cargo clippy ... -- -D warnings` 以 `unused-variables` 失败。
- **测试失败**：临时注入 `assert_eq!(1, 2)`，`cargo test` 返回失败。
- **生产审计自检**：
  - 检测到 8 个预期违规 fixture：unwrap、expect、panic、缺少 SAFETY 注释、全局 allow、未登记 allow、async、线程无 join；
  - 通过 3 个安全 fixture：测试代码忽略、带 SAFETY 注释的 unsafe、已登记 allow。

## 实际验证

- `cargo fmt --all -- --check`：通过。
- `cargo clippy --locked --workspace --all-targets -- -D warnings`：通过。
- `cargo check --locked --workspace --all-targets`：通过。
- `cargo test --locked --workspace -- --test-threads=1`：**213 passed, 0 failed, 2 ignored**（本机配置了 FFmpeg 与 Noto Sans SC 字体）。
- `node tests/quality/check-rust-quality.mjs --self-test`：通过。
- `node tests/quality/check-rust-quality.mjs`：通过，**79 个生产 Rust 文件**受审计，3 个 unsafe 文件已登记，allow 例外已评审。
- `node tests/architecture/check-dependencies.mjs --self-test`、`node tests/architecture/check-dependencies.mjs`、`node experiments/tools/check-boundary.mjs`：通过。
- OpenSpec strict：通过。
- Markdown 链接：595 links / 0 broken。

## 边界

- 本环境没有 GitHub 托管 runner，未声称远程 quality workflow 已运行；注入验证与等价命令在本地执行。
- CI runner 未配置 FFmpeg 与 Noto Sans SC 字体；依赖真实媒体的测试会按仓库约定显式打印 `not_run`，不会伪造通过。本机带 FFmpeg 与字体的完整测试结果为 213 passed。
- 审计脚本是静态源码扫描，不展开宏或生成代码；Clippy、cargo check、cargo test 与现有集成测试共同补充。
- 当前生产代码没有 async；未来出现 async 时审计会阻断，需补充有界异步与资源释放的设计和评审。
- 质量例外需要人工维护；脚本会阻止未登记 allow、无 SAFETY 注释的 unsafe 和缺失安全测试，但不会自动判断未来例外的合理性。
