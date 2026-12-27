# 6.8 Encoder selection 进入 Production Plan / Job validation（partial）

## 已完成

- `MediaEncodeSpec` 新增可选字段（serde default）：
  ```rust
  video_encoder_selection: Option<VideoEncoderSelection>
  ```
- `compile_production`：
  - 当 video_codec == libopenh264 时写入：
    ```rust
    VideoEncoderSelection {
        encoder: "libopenh264",
        requested: None,
        fallback_used: false,
        reason: SoftwareBaseline,
    }
    ```
  - 非 libopenh264 时保持 None（后续仍由 provider 拒绝）。
- Job `NodeParameters::MediaCompose` 执行前：
  - 若 spec.video_encoder_selection 存在，要求
    selection.encoder == spec.video_codec，否则 PlanStructure 错误。

## 验证

- cargo check --release --workspace --all-targets：通过
- compiler_contract：**14 passed**
  - production plan 的 encode spec 中 video_encoder_selection 为
    libopenh264 / not fallback / SoftwareBaseline。
  - 新增 mismatch 断言：video_codec 改为 h264_nvenc 后
    `MediaEncodeSpec::validate_encoder_selection()` 返回 PlanStructure。
- 上一完整 full：**476 passed / 0 failed / 2 ignored**
- 本轮未跑 full；尚未为 job mismatch 分支加独立测试。

## 6.8 仍未勾

- 真正无独显 H0 环境样片；
- 动态硬件 encoder 选择尚未提供给 Production compiler；
  selection 目前是软件基线的显式计划记录；
- vfr/画质等价、设备归属未确认。
