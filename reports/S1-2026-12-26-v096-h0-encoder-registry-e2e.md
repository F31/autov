# 6.8 Encoder report registry 持久化 Host E2E（2026-12-27）

新增 `apps/autov-app/tests/encoder_registry_host_contract.rs`：

- `probe_video_encoders_persists_registry_report`
- 使用真实 `autov-worker` 进程 + `worker_providers`；
- HostService::new 构造 app host；
- `HostRequest::ProbeVideoEncoders`：
  - 返回 HostResponse::VideoEncoderCapabilities(report)；
  - 断言 report.software_default=libopenh264 / software_listed /
    software_probe_ok；
- 再调用 `HostRequest::ListCapabilitySnapshots`：
  - 查询持久化的 capability registry snapshots；
  - 找到 MediaOps entry；
  - 断言 entry.video_encoders == Some(&report)。

这覆盖了此前尚未验证的 service handler：
ProbeVideoEncoders → providers.media_ops → attach report → persist snapshot
→ ListCapabilitySnapshots 验证。

## 结果

- 新 Host E2E 测试：**passed**（4.52s）
- 上一完整 release full：476 passed / 0 failed / 2 ignored
- 本轮未再跑 full。

## 6.8 仍未勾

- 真正无独显 H0 环境样片；
- encoder report 与 Plan/Job encoder selection 的关联/持久记录；
- h264_mf/qsv 设备归属；
- bitrate/颜色/画质等价。
