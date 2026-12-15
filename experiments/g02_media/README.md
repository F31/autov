# G02 时间与音频样本 Oracle 初始切片

本 crate 是 S0 G02 的隔离实验代码，只实现精确时间、帧/样本边界、VFR 展示帧映射和确定性音频脉冲 WAV 的 oracle。它不属于生产 Composition 时钟，也不会被生产 crate 引用。

## 已覆盖

- 整数 Tick + 有理 Timebase 的 **精确帧索引计算**：`frame_index_ceil(t, fps) = ceil(t * fps)`；
- 半开区间 `[start,end)` 的帧范围：`first_frame`、排他 `end_frame_exclusive`、`frame_count`；
- 24fps、30fps、30000/1001 等有理帧率，不依赖浮点累计；
- 音频样本范围：按目标采样率的绝对时刻计算起止样本；
- VFR 展示帧映射：按展示区间覆盖目标采样时刻；重复 PTS、空时长、重叠帧被拒绝，未被覆盖的 gap 返回错误；
- 16-bit PCM mono WAV 编码与固定幅度音频脉冲生成；
- 时间/区间/fixture 类型支持 JSON 序列化往返。
- 真实 FFmpeg 探针（`ffmpeg_cfr_probe`）：用 `libopenh264` 对 64 帧位编码帧号 fixture 做 H.264 编码、裁剪、重新编码和解码，验证 `[10/30,20/30)` 秒得到帧 10..19（10 帧）。
- 真实 FFmpeg 音画探针（`ffmpeg_av_sync_probe`）：将 60 帧 H.264 视频（闪光帧 15/45）与 48kHz AAC 音频（脉冲样本 24000/72000）封装为 MP4，使用 ffprobe 验证流元数据，并解码测量音画偏移（当前 0.0ms，阈值 50ms）。
- 真实 FFmpeg VFR 探针（`ffmpeg_vfr_probe`）：构造带精确 PTS 的 13 帧 VFR 源，验证时基/帧身份与 oracle 的目标帧映射，并用 `fps=30:round=down` 输出 16 帧 CFR 结果逐帧比对。
- 真实 FFmpeg Alpha/色彩探针（`ffmpeg_alpha_color_probe`）：验证 PNG RGBA 无损往返、50% Alpha 叠加黑/白背景、Rec.709 元数据（通过 `h264_metadata` 写入）、实心色块与灰度渐变。
- 真实 FFmpeg 速度/转场探针：`ffmpeg_speed_probe` 验证 2x/0.5x 播放速度下的源帧序列；`ffmpeg_transition_probe` 验证 3 帧重叠的 57 帧转场输出与非转场帧身份。
- 固定 fixture 文件与 SHA-256 manifest：`fixtures/` 下保存 CFR/VFR/速度/转场/音画同步/Alpha/色彩原始 fixture；探针直接读取这些固定文件，`tests/fixtures_manifest.rs` 校验文件哈希、大小及与生成函数的一致性。
- 损坏输入探针（`ffmpeg_corrupt_input_probe`）：截断 MP4、随机垃圾与空文件均不得被解码为完整 64 帧视频。
- 拼接探针（`ffmpeg_concat_probe`）：30+30 帧拼接输出 60 帧，帧序列 0..59 保持。
- 编码器时间合同探针（`ffmpeg_encoder_equivalence_probe`）：`libopenh264` 64 帧身份通过；`h264_nvenc` 因 64x64 低于最小尺寸失败；`h264_mf` 64 帧身份通过，但未确认其是否使用硬件设备。

## 尚未覆盖（任务 1.3 的 fixture/oracle 验证已完成；以下为后续 Base/S1 扩展验收项，保持 not_run）

- 完整裁剪（首段/尾段/跨段）与更多拼接变体；
- 透明 Alpha 与 Rec.709 色块/渐变的更多组合（多 Alpha 级、多背景色、HDR/10-bit、跨设备）；
- VFR PTS 的异常全矩阵（缺帧、负 PTS、重复展示区间等完整规范化策略）；
- 长时间片首尾时钟漂移、编码 delay/padding、mux 时间戳的完整实际验证；
- 预期 oracle 结果的独立 JSON 向量文件尚未生成（当前由测试与探针内断言固化）；

## 检查命令

```powershell
cargo fmt --manifest-path experiments/Cargo.toml --all -- --check
cargo clippy --manifest-path experiments/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path experiments/Cargo.toml
```

当前测试：G02 17 项全部通过；G06 7 项全部通过（workspace 测试）。

真实 FFmpeg 探针（需要先设置 `AUTOV_FFMPEG`）：

```powershell
$env:AUTOV_FFMPEG = '<path-to-ffmpeg.exe>'
cargo run --manifest-path experiments/Cargo.toml -p autov-g02-media --bin ffmpeg_cfr_probe
cargo run --manifest-path experiments/Cargo.toml -p autov-g02-media --bin ffmpeg_av_sync_probe
cargo run --manifest-path experiments/Cargo.toml -p autov-g02-media --bin ffmpeg_vfr_probe
cargo run --manifest-path experiments/Cargo.toml -p autov-g02-media --bin ffmpeg_alpha_color_probe
cargo run --manifest-path experiments/Cargo.toml -p autov-g02-media --bin ffmpeg_speed_probe
cargo run --manifest-path experiments/Cargo.toml -p autov-g02-media --bin ffmpeg_transition_probe
cargo run --manifest-path experiments/Cargo.toml -p autov-g02-media --bin ffmpeg_corrupt_input_probe
cargo run --manifest-path experiments/Cargo.toml -p autov-g02-media --bin ffmpeg_concat_probe
cargo run --manifest-path experiments/Cargo.toml -p autov-g02-media --bin ffmpeg_encoder_equivalence_probe
```

固定 fixture 重新生成与校验：

```powershell
cargo run --manifest-path experiments/Cargo.toml -p autov-g02-media --bin generate_fixtures
cargo test --manifest-path experiments/Cargo.toml -p autov-g02-media --test fixtures_manifest
```

开发工具链的版本、二进制哈希和许可记录见 `experiments/tools/ffmpeg.lock.yaml`；FFmpeg 二进制不提交到仓库。

## 依赖与许可

- `serde` 1.0.230、`serde_json` 1.0.157、`sha2` 0.10.9（均为 MIT OR Apache-2.0），用于类型序列化、测试 fixture 往返与 fixture 哈希；锁文件见 `experiments/Cargo.lock`。
- 其余锁定的传递依赖许可为 MIT/Apache-2.0/Unlicense/Unicode-3.0 兼容组合。

## 设计模式与边界

当前使用**类型化值对象/错误**和纯函数；未引入时钟服务、trait 抽象或通用调度器。没有真实变化点时不提前建立接口。后续生产 C01/C05 在 S0.5 冻结后再设计正式 Ports/Adapters。
