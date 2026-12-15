# G01 增量报告：Lumina 可行性 Spike

- 实验：G01 — 主 2D Renderer 证伪
- 状态：in_progress（Lumina 候选整体未完成/未通过；仅 Skia CPU 最小子集通过）
- 对应任务：`build-base-v092#1.2`（未完成，未勾选任何 OpenSpec 任务）
- 计划：`experiments/plans/G01.md`
- 样本规格：`experiments/g01/render-spec-spike.json`
- 日期：2026-12-15（UTC+08:00）
- 执行者：lumina-spike（隔离 subagent）

## 候选、来源与环境

- 候选包：crates.io `luminafx-cli` 0.5.0（bin `lumina-cli.exe`），MIT，rust-version 1.88。
  - `.crate` 大小 44,254 字节，SHA-256 `7e5969457020bc0a0ef3547f2d5cf9814e137ea420bef50fd1c6a06417256c53`，与 crates.io 登记 checksum 一致。
  - `.cargo_vcs_info.json`：git sha1 `5c7de5312ee94383e01fe2475cdc93e7601624db`（tag `v0.5.0`），`path_in_vcs = tools/lumina-cli`。registry 中六个 `luminafx-*` 0.5.0 crate 均来自该 commit；crate 内 `src/main.rs` 与 tag `v0.5.0` 逐行一致。
  - **版本差异**：任务给出的上游 main commit `821bcef9da3a13a6b1b02d683d9cc4e83103a7b6` 已 clone 并确认，但它不是 `v0.5.0`：该 commit 的 workspace version 为 0.6.0（未发布开发版），`v0.5.0` tag 指向 `5c7de5312ee94383e01fe2475cdc93e7601624db`。实际安装的是 crates.io 0.5.0，不是从 `821bcef` 构建。
  - LICENSE SHA-256 `4ec6b35636ba02d0c1852f1f7e284fd618c9d5d1a907dbb601ea96edcd2ab239`（MIT，Copyright (c) 2026 Sakar Hashim）。
  - crate Cargo.lock 锁定 334 个包，关键依赖：`tiny-skia` 0.12.0、`wgpu` 0.20.1、`vello` 0.2.1、`fontdue` 0.9.4、`image` 0.25.10、`resvg` 0.47.0、`rayon` 1.12.0。
  - `cargo install --locked` 警告锁定版本中有 yanked 包：`serde 1.0.229`、`serde_core 1.0.229`、`serde_derive 1.0.229`、`pin-project-lite 0.2.17`。
- 安装方式（隔离、非全局）：`cargo install luminafx-cli --version 0.5.0 --locked --root experiments/g01/lumina/_external/install`，`CARGO_HOME`、`CARGO_TARGET_DIR` 均指向 `experiments/g01/lumina/_external/`。
  - 安装退出码 0；wall time 635.99s；cargo 输出 `Finished release profile [optimized] target(s) in 10m 35s`。
  - 产物 `_external/install/bin/lumina-cli.exe`：22,878,720 字节，SHA-256 `363d98bb28cbceed79011b51614216452609154029c02101b4c73bc506d6231b`。
  - 实际占用：install 21.8 MiB；cargo-home 396.5 MiB；target 1204.8 MiB；`_external` 合计 1,685.2 MiB（约 1.65 GiB，含 clone/registry/target/probe 构建）。
- 运行环境：Windows 11 家庭版 10.0.26300 x64；Intel Core Ultra 9 275HX（24 核/24 线程）；31.4 GB RAM；`rustc 1.100.1` / `cargo 1.100.1`。
- 实际 GPU/adapter：probe 枚举到 Intel Graphics（Vulkan/DX12/GL）与 NVIDIA GeForce RTX 5090 Laptop（Vulkan/DX12）等 6 个 adapter，但 Lumina Vello 0.5.0 源码以 `force_fallback_adapter: true` 请求 adapter，并在 Vello 使用 `use_cpu: true`；实际选中 `Microsoft Basic Render Driver`（backend Dx12，vendor 0x1414，device 0x008c，`device_type: Cpu`）。**未使用硬件 GPU，不得宣称 GPU 路径。**
- FFmpeg：G02 锁定的 winget LGPL 构建（`ffmpeg n8.1.3-27-g8dca1586f4`，sha256 `9F3683…D861`，锁定 ffprobe sha256 `D93588…6BEA`）不含 `libx264`。仅补充性使用本机已有的 GPL 构建 `ffmpeg N-128198-g37515cfd87-20261029`（sha256 `92d81d2c1a121fb508a3510016296562572c7d3f19616c1b46aca970efbd38e3`，不在 G02 lock），不计入 G02 工具链门槛。

## 输入、翻译与 Fixture

- 输入 RenderSpec SHA-256 `23c5f28db0f710001e344479b4db03bcc5c1496833fa899c21e7b8bd76b593a8`；场景 `experiments/g01/lumina/g01-lumina-spike.lsf` SHA-256 `681831702163b99704906eba700e7ba02ea7d1cf93fdb5b98aca4b50ea759328`。
- LSF 翻译：640x360、30fps、duration 2.0、背景 `#102030`；`version`、`meta`（title/author/created_at）、`assets.fonts`、`events: []` 齐全。v0.5.0 的 `Text` 不支持多行/自动换行，因此拆成 `title`（`自动视频 · 精确时间`）与 `subtitle`（`Frame 30fps 测试`）两个 Text；`TextProps.y` 是基线（不是左上角），RenderSpec 的文本块顶 y=50 译为基线 y=86 和 y=130（行高 44），x=40、font_size=36、颜色 `#FFFFFF`。
- 矩形：RenderSpec 的 `color` 译为 Lumina `fill`；`mover` 80x40、`#E04040`、y=220，timeline 从 0.0s 的 x=60 线性到 2.0s 的 x=500；`overlay` 130x110、`#000000`、opacity 0.5、x=470、y=20；z_index 为 mover=1、text=2、overlay=3。
- 字体：`C:/Windows/Fonts/simhei.ttf`，9,745,792 字节，SHA-256 `9b1959db3b3abeb7efdaec26edf7dfe871a6039de8d614af7248575207be629e`。**SimHei 为 Windows 专有系统字体，不能再分发**；本次只读取本机已安装字体，未复制进仓库；正式 G01 必须改用许可可接受的 CJK 字体（如 OFL 的 Noto Sans SC / Source Han Sans）或记录获批替代。
- 缺字探针场景：`experiments/g01/lumina/g01-missing-glyph-probe.lsf`（`自动视频` + `😀`/U+E000），用于检查缺字行为。
- 完整证据与日志位于 `experiments/g01/lumina/renders/`（含 `logs/`、`skia/`、`vello/`）；候选源码/构建/安装位于 `experiments/g01/lumina/_external/`；该目录与本目录的构建/渲染产物已被 `experiments/g01/lumina/.gitignore` 忽略。

## 实际结果

| 检查项 | 实际结果 | 判定 |
|---|---|---|
| 场景验证 | `validate` 输出 `ok`；JSON `{"valid": true, "errors": [], "warnings": []}` | PASS |
| 帧尺寸/数量 | 60 个 `frame_0000.png`–`frame_0059.png`，均 640x360、RGBA、alpha=255 | PASS |
| 背景 | 像素 (5,5) = (16,32,48)，即 `#102030` | PASS |
| 50% 黑色覆盖层 | 内部多点 (480,30)/(535,75)/(590,120) 均为 (8,16,24)；覆盖层外为背景色；无通道误差 | PASS（仅不透明底上的实心覆盖层） |
| 移动矩形 | 60 帧纯红区域 bounding box 与 x=60+440·frame/60 的整数覆盖区间一致（左右边界最大误差 0px，y 恒为 220..259）；t=0/0.5/1.0/1.9666667 采样均为 (224,64,64) 且旧位置恢复背景 | PASS |
| 中文/英文文本 | 标题白像素 2,391（bbox [46,57,395,88]）；副标题 1,559（bbox [42,101,325,133]）；放大图人工确认 `自动视频 · 精确时间` 与 `Frame 30fps 测试` 字形正确、无 tofu；Pillow 逐字栅格检查 10 个 CJK 字符均为不同非空字形且不同于 `.notdef` | PASS（本样本字符） |
| 缺字行为 | 缺字探针中 `😀`/U+E000 被画成两个可见 tofu 方框（162 白像素，bbox [44,103,106,131]）；CLI/validate **无任何缺字警告或错误** | 可见但未报告，G01 门槛缺口 |
| 随机 seek | `--preview 0.0/0.5/1.0/1.9666667` 与连续序列帧 0/15/30/59 的 PNG **SHA-256 全部相同**，逐像素 max_abs_diff=0、差异像素 0 | PASS（4 个时间点） |
| 连续重复渲染 | 两次独立 PNG 序列导出 60/60 帧 SHA-256 完全一致 | PASS |
| 后端 | Skia/tiny-skia CPU 可用；Vello/wgpu 在 DX12 软件 adapter 上连续崩溃 | 部分 |
| Vello 实际设备 | `force_fallback_adapter=true` + `use_cpu=true`；选中 Microsoft Basic Render Driver（DX12，Cpu）；真实 RTX 5090/Intel GPU 未被使用 | 软件回退，非 GPU |
| Vello 运行 | `--backend vello --preview 0.0` 退出码 `-1073741819`（0xC0000005 访问冲突），两次（30.84s / 23.45s）均无输出文件；`LUMINA_DISABLE_VELLO=1` 可干净报错退出 1 | FAIL |
| MP4（G02 锁定 FFmpeg） | 退出 1：`Unrecognized option 'x264-params'`、`Error: writing frames to ffmpeg`，无输出文件 | FAIL |
| MP4（本机 GPL FFmpeg，补充） | 退出 0，1.215s，`g01-skia-gpl-ffmpeg.mp4` 15,094 字节，SHA-256 `de4e9b720dd5255931ac377885c96e10672f2a80c6dbb622117503e95ae6e6ef`；ffprobe：h264 High、640x360、yuv420p、30/1、60 帧、2.000s、bt709/bt709/bt709/tv | PASS（非 G02 锁定工具） |
| G01 固定环境视觉阈值（≤2/≤0.1%） | 本次 seek vs 连续为 0 差异，满足；但未做完整 R1–R5 固定环境矩阵 | 部分/not_run |
| 资源/性能/取消/安全等门槛 | 未运行（见未测项） | not_run |

证据帧 SHA-256（`renders/skia/`）：

- `seq_a/frame_0000.png` = `62ce3643463f51636fa93477b8a36dc7d5c58da6135a1829b4c85f50dd9b6427`（等于 `previews/preview_t0.0.png`）
- `frame_0015.png` = `f006cb869c6ad6f216782f9eeba5286af41d2e20232fba54fb27fc12dbe5fb9b`（等于 `preview_t0.5.png`）
- `frame_0030.png` = `42fa1cf0b3f4121e2d043320a5237e502419a55f546cd03f9429de4124c687d6`（等于 `preview_t1.0.png`）
- `frame_0059.png` = `e2a9843883628e42695d945b2896979a02a4addb8a32fe6e32609eb6ebfa5ba7`（等于 `preview_t1.9666667.png`）

## 执行命令与实际输出

```text
# 获取候选（只用于获取源码/包）
git clone https://github.com/SakarZaidan/lumina.git experiments/g01/lumina/_external/lumina-src
# => HEAD 821bcef9da3a13a6b1b02d683d9cc4e83103a7b6，workspace version 0.6.0（非 v0.5.0）
git worktree add --detach ...\lumina-v0.5.0 v0.5.0
# => tag commit 5c7de5312ee94383e01fe2475cdc93e7601624db；crate .cargo_vcs_info 同值

# 隔离安装（CARGO_HOME / CARGO_TARGET_DIR 均在 experiments/g01/lumina/_external 下）
cargo install luminafx-cli --version 0.5.0 --locked --root experiments\g01\lumina\_external\install
# => exit 0, 635.99s; Finished release profile ... in 10m 35s; Installed package luminafx-cli v0.5.0

# CLI 版本与验证（工作目录 experiments/g01/lumina）
lumina-cli --version            # => luminafx-cli 0.5.0
lumina-cli validate g01-lumina-spike.lsf          # => ok（exit 0）
lumina-cli validate g01-lumina-spike.lsf --json   # => valid:true, errors:[], warnings:[]

# Skia CPU 顺序渲染（两次）
lumina-cli --scene g01-lumina-spike.lsf --output renders\skia\seq_a --format png --backend skia --verbose
# => exit 0; 60 帧; wall 0.989s; [lumina] render complete in 80.84ms
lumina-cli --scene g01-lumina-spike.lsf --output renders\skia\seq_b --format png --backend skia --verbose
# => exit 0; 60 帧; wall 1.052s; [lumina] render complete in 96.48ms

# 随机 seek（独立进程，单帧 PNG）
lumina-cli --scene g01-lumina-spike.lsf --output renders\skia\previews\preview_t0.0.png --preview 0.0 --backend skia
lumina-cli --scene g01-lumina-spike.lsf --output renders\skia\previews\preview_t0.5.png --preview 0.5 --backend skia
lumina-cli --scene g01-lumina-spike.lsf --output renders\skia\previews\preview_t1.0.png --preview 1.0 --backend skia
lumina-cli --scene g01-lumina-spike.lsf --output renders\skia\previews\preview_t1.9666667.png --preview 1.9666667 --backend skia
# => 均 exit 0; wall 0.985 / 0.926 / 0.916 / 1.011s

# 像素与确定性分析
python analyze_frames.py
# => SUMMARY passed=17 failed=0 total=17
# （分析脚本首次对非整数右边界多算 1px；逐帧核对 bbox 后修正预期为 floor(right)-1，渲染输出未变，修正后全部通过）

# MP4：G02 锁定 LGPL FFmpeg（PATH 指向其 bin）→ 失败
lumina-cli --scene g01-lumina-spike.lsf --output renders\skia\g01-skia-locked-ffmpeg.mp4 --format mp4 --backend skia --quality standard --verbose
# => exit 1; Unrecognized option 'x264-params'; Error splitting the argument list: Option not found
#    Error: writing frames to ffmpeg / Caused by: 管道已结束。 (os error 109); 无输出文件

# MP4：本机已有 GPL FFmpeg（仅补充证据，不在 G02 lock）→ 成功
lumina-cli --scene g01-lumina-spike.lsf --output renders\skia\g01-skia-gpl-ffmpeg.mp4 --format mp4 --backend skia --quality standard --verbose
# => exit 0; [lumina] render complete in 338.09ms; Export complete; 15,094 bytes
```

Vello 与 adapter probe：

```text
lumina-cli --scene g01-lumina-spike.lsf --output renders\vello\preview_t0.0.png --preview 0.0 --backend vello
# => exit -1073741819 (0xC0000005); 30.84s（RUST_LOG=info），重试 23.45s（RUST_LOG=warn），无输出文件
# wgpu 日志：Adapter Dx12 AdapterInfo { name: "Microsoft Basic Render Driver", vendor: 5140, device: 140,
#            device_type: Cpu, driver: "", driver_info: "", backend: Dx12 }
# 源码：crates/lumina-renderer/src/vello_backend.rs 中 force_fallback_adapter: true（行 86）、
#       vello RendererOptions { use_cpu: true, ... }（行 107）；注释提到 Windows DX12-WARP 会 abort（TD-20）
LUMINA_DISABLE_VELLO=1 lumina-cli ... --preview 0.0 --backend vello
# => exit 1; Rendering failed: vello backend disabled by LUMINA_DISABLE_VELLO=1

# 独立 probe（wgpu 0.20.1，复刻 Lumina 的 adapter 请求）
cargo build --release   # 98.32s
...\target\release\g01-lumina-adapter-probe.exe   # exit 0, 5.72s
# enumerated_adapters=6（Intel Graphics Vulkan/DX12/GL；NVIDIA RTX 5090 Laptop Vulkan/DX12；
#                        Microsoft Basic Render Driver DX12 Cpu）
# selected_fallback_adapter: name="Microsoft Basic Render Driver" backend=Dx12 device_type=Cpu
# device_created=true
```

## 失败、异常与未测项

| 项 | 现象/原因 | 处置 | 是否保留 |
|---|---|---|---|
| Vello/wgpu 渲染 | `Microsoft Basic Render Driver`（DX12 CPU）路径上 0xC0000005 崩溃，两次复现，无输出 | 不声称 GPU；Skia CPU 路径完成其余检查；`LUMINA_DISABLE_VELLO=1` 可绕过探测但 Vello 不可用 | 是 |
| MP4 与 G02 FFmpeg | Lumina 0.5.0 硬编码 `libx264`/`-x264-params`；G02 锁定 LGPL FFmpeg 无 libx264 | 记录为工具链阻塞；补充使用本机 GPL FFmpeg 验证 MP4 路径并标注非锁定工具 | 是 |
| 缺字报告 | `😀`/U+E000 渲染为 tofu 方框，但 validate/render 无警告、无结构化错误 | 记录为 G01 中文“缺字必须可见地报告”门槛缺口，未修复 | 是 |
| 依赖告警 | 锁定 Cargo.lock 中 4 个包已 yanked | 记录；未更换版本，未做 SBOM 审计 | 是 |
| 未测项 | 完整 R1（换行、缺字回退、emoji/彩色字形、1080p）、R2–R5、Vello 全序列/像素一致性、透明画布/Alpha 导出（webm-alpha/mov/exr）、WebM/GIF/EXR、动模糊/转场、P95 性能/内存/显存/取消、并行渲染、安全隔离与网络/脚本限制、334 个依赖的完整许可/SBOM、GPL FFmpeg 的正式许可结论 | 全部保持 `not_run`/未完成；本报告只覆盖最小 spike 子集 | 是 |
| 分析脚本 oracle | 初版对矩形非整数右边界预期多 1px | 已修正预期公式并复验 17/17；渲染输出未改动 | 是（已修正） |

## 许可、安全与隐私

- 候选 Lumina：MIT（LICENSE 已核对）；但 334 个传递依赖的完整许可/SBOM 审计**未完成**，不能据此声明供应链许可已通过。
- SimHei：Windows 专有系统字体，不能再分发；仅从本机读取用于 spike；正式 G01 需可再分发 CJK 字体与许可记录。
- 安全/隔离：全部实验文件位于 `experiments/g01/lumina/`（`_external`、渲染输出、日志均被本地 `.gitignore` 忽略）；未加入生产依赖，未修改 `experiments/registry.yaml`、`experiments/plans/G01.md`、`experiments/g01/README.md` 或实验 workspace 的共享 Cargo 文件；未提交、未 push；未调用任何付费服务、登录、云渲染或网络 API。网络仅用于 clone 上游仓库与从 crates.io 获取候选包/依赖。
- 未使用外部图片/视频/音频素材；无密钥或敏感日志；渲染在本机 CLI 内完成。

## 结论与下一步

- **结论：部分结果，Lumina 候选未通过 G01 门槛，不能冻结为默认 Renderer。** Skia（tiny-skia 0.12.0）CPU 路径在本次 640x360 最小 spike 的已验证子集上通过：中文无 tofu、尺寸/帧数/背景/Alpha、60 帧线性运动、4 个时间点随机 seek 与连续渲染逐字节一致、重复导出逐字节一致，并可产出 PNG 与（配合含 libx264 的 FFmpeg）MP4。Vello/wgpu 在本机是软件 fallback adapter 且崩溃，不可用/不可宣称 GPU；缺字不会被告警；SimHei 不可再分发；G02 锁定 FFmpeg 无法完成 Lumina 的 MP4 导出。
- **架构漂移自查**：本任务仅新增隔离实验文件与报告；未新增生产层级/组件/依赖，未改状态所有权或数据契约，未改动共享计划/registry，不以实验替代正式 Runtime。结论：无架构偏移，但 G01 选型证据仍不完整。
- **证据位置**：`experiments/g01/lumina/g01-lumina-spike.lsf`、`g01-missing-glyph-probe.lsf`、`analyze_frames.py`、`adapter_probe/`、`renders/logs/`（安装/验证/渲染/Vello/FFmpeg/分析日志）、`renders/skia/`、`_external/adapter-probe-output.txt`。
- **需要后续决定/审批**：是否保留 Vello 作为候选后端（当前环境不可用且设计上为 CPU fallback）；CJK 字体替换与许可；缺字必须结构化报告；MP4 编码器/FFmpeg 工具链策略（G02 锁定 FFmpeg 与 Lumina 硬编码 libx264 的冲突）。在补齐完整 G01 矩阵与证据前，任务 `build-base-v092#1.2` 保持未完成。
