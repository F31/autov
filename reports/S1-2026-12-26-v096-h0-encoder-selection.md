# 6.8 H0 编码器选择与软件回退（partial）

## 已完成

`contracts/autov-contracts/src/media_encoder.rs` 新增：

```rust
VideoEncoderSelectionReason {
    SoftwareBaseline,
    HardwareCandidate,
    SoftwareFallback,
}
VideoEncoderSelection {
    encoder,
    requested: Option<String>,
    fallback_used: bool,
    reason,
}
```

`VideoEncoderCapabilityReport::select_h264_encoder(preferred)`：

- 若软件基线 `libopenh264` 不可用/list失败/probe失败 →
  `UnsupportedCapability`（不假装有可用编码器）；
- preferred=None / preferred=libopenh264 →
  `encoder=libopenh264, fallback_used=false, reason=SoftwareBaseline`；
- preferred 为其他编码器：
  - 仅当该条目存在、kind != Software 且 encode_probe_ok=Some(true) →
    `encoder=preferred, fallback_used=false, reason=HardwareCandidate`；
  - 否则 → `encoder=libopenh264, fallback_used=true,
    reason=SoftwareFallback`，requested 保留；
- 不改变生产默认 `libopenh264`，不把硬件 probe 成功称为 GPU 加速。

## 验证

- encoder probe 真实测试新增：
  - baseline 选择 = libopenh264 not fallback；
  - 不存在 preferred → libopenh264 fallback_used=true / requested 保留；
  - preferred h264_nvenc：
    - 若本地 probe ok → h264_nvenc/HardwareCandidate/not fallback；
    - 否则 → libopenh264/SoftwareFallback；
  - 本机 probe 结果 libopenh264/nvenc/qsv/mf true；
- 目标真实测试 passed。
- 新增负向断言：即使本机 h264_nvenc probe=true，
  `cut_video(MediaCutRequest.video_codec="h264_nvenc")` 仍返回
  UnsupportedCapability；生产路径仍只接受 libopenh264。
- release full workspace：**476 passed / 0 failed / 2 ignored**
  （多次 LNK1104 重试后成功）。

## 6.8 仍未勾

- 真正无独显 H0 设备样片验证未做；
- 生产 compose/cut 等仍固定 libopenh264，selection 尚未接入 Plan/Job 持久记录；
- 未做候选输出时间戳/质量等价；
- 未确认 h264_mf/qsv 设备归属；
- 未接 capability/device registry。
