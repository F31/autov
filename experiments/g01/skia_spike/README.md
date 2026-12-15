# G01 rust-skia spike

这是 G01 的隔离可行性 spike，读取 `experiments/g01/render-spec-spike.json`，使用
`skia-safe =0.159.0` 的 CPU raster 路径渲染 640x360 样本。

```powershell
cargo run --manifest-path experiments/Cargo.toml -p autov-g01-skia-spike
cargo build --release --manifest-path experiments/Cargo.toml -p autov-g01-skia-spike
```

默认输出：`out/frames/frame_0000.png` 至 `frame_0059.png`。`out/` 被 git 忽略；四个
样本帧保存在 `samples/`，证据见
`experiments/reports/G01-2026-12-15-skia-spike.md`。

可选参数为 `[spec_path] [output_dir]`；默认读取 `../render-spec-spike.json`。环境变量
`AUTOV_G01_WRITE_ALL_PNG=0` 时只写 seek/检查帧，否则写全部帧。

1080p30 10s 切片：

```powershell
cargo run --release --manifest-path experiments/Cargo.toml -p autov-g01-skia-spike -- `
  experiments/g01/render-spec-1080p10s.json experiments/g01/skia_spike/out-1080p10s
```

`samples-1080p10s/` 保存代表帧；证据见
`experiments/reports/G01-2026-12-15-skia-1080p10s.md`。

## R1 文本探针

```powershell
cargo run --manifest-path experiments/Cargo.toml -p autov-g01-skia-spike -- `
  experiments/g01/render-spec-r1-text-probe.json experiments/g01/skia_spike/out-r1-text
```

该规格启用 Noto Sans SC 主字体 + Segoe UI Symbol/Emoji fallback、自动换行和缺字
报告；负向缺字规格为 `experiments/g01/render-spec-missing-glyph.json`。证据见
`experiments/reports/G01-2026-12-15-skia-r1-text-probe.md`。

透明背景/Alpha 探针：

```powershell
cargo run --manifest-path experiments/Cargo.toml -p autov-g01-skia-spike -- `
  experiments/g01/render-spec-alpha-probe.json experiments/g01/skia_spike/out-alpha
```

该规格使用 `#RRGGBBAA` 颜色与透明画布；代表帧在 `samples-alpha/`，证据见
`experiments/reports/G01-2026-12-15-skia-alpha-probe.md`。

当前限制：不提供多行自动换行、复杂文本 shaping、缺字回退、GPU 或媒体输入；字体为
Windows 系统 SimHei，仅用于本机可行性 spike。正式 G01 需替换许可兼容字体并补全
1080p30、性能、Alpha/色彩与安全门槛。
