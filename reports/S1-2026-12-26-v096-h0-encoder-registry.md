# 6.8 Encoder report 持久化到 capability registry（partial）

## 已完成

- `CapabilityRegistryEntry` 新增可选字段（serde default）：
  ```rust
  video_encoders: Option<VideoEncoderCapabilityReport>
  ```
- `capability_registry::attach_video_encoder_report(snapshot, report)`：
  - 找到 CapabilityId::MediaOps 条目并写入 report；
  - 找不到 → UnsupportedCapability；
  - 调 snapshot.validate()。
- `HostRequest::ProbeVideoEncoders` handler：
  - 先经 providers.media_ops.execute(ProbeEncoders) 得到报告；
  - current_capability_registry() 构造当前快照；
  - attach_video_encoder_report 写入 MediaOps entry；
  - persist_registry_snapshot 持久化；
  - 仍返回 HostResponse::VideoEncoderCapabilities(report)。
- 旧 snapshot 因 serde default 可缺省该字段。

## 验证

- `cargo check --locked --release --workspace --all-targets`：通过
- capability_disclosure_contract：**4 passed**
- capability_registry_contract：**2 passed**
- autov-core --lib：新增 `attach_video_encoder_report_updates_media_ops_snapshot_hash`
  测试通过（3 passed，验证 report 写入 MediaOps entry、snapshot hash 变化）。
- 上一完整 full：**476 passed / 0 failed / 2 ignored**
  （本轮再次尝试 full 又因 LNK1104 文件占用失败，未到断言；需干净环境复验）。
- 未新增 service 端 Handler 的专门持久化测试；需后续补调用
  ProbeVideoEncoders 后读取 registry snapshot 验证。

## 6.8 仍未勾

- 真正无独显 H0 环境样片仍未运行；
- encoder report 已入 snapshot 但未与 Plan/Job 的 encoder selection 关联；
- selection 未接 Plan/Job 持久记录；
- h264_mf/qsv 设备归属未确认；
- 未做 bitrate/颜色/画质等价。
