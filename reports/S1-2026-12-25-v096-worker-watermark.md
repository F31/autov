# 6.7 Worker 低磁盘水位与按需卸载（2026-12-25，partial）

- WorkerProcessClient::run 在 spawn/acquire 前检查 staging 所在卷可用磁盘：要求 >= disk_limit + 256 MiB 安全水位。不足时先卸载 idle pool，再返回 Io 错误（带自由空间/需求/建议），避免继续 spawn。
- WorkerSessionPool::shutdown_idle 清空 idle queue（Drop 终止系统拥有 worker）；WorkerProcessClient::unload_idle_workers 显式暴露。
- Windows 通过 GetDiskFreeSpaceExW；unsafe 注明 NUL 终止 UTF-16 buffer 与 out pointer 不变量；非 Windows 返回 None（不改变旧路径）。
- 测试：
  - worker_low_disk_watermark_rejects_before_spawning：huge disk_mb→Io/watermark 错误、spawn_count=0。
  - worker_session_pool_reuses_same_limits_and_separates_other_limits：2 idle worker 后 unload_idle_workers=2、idle=0、两个 PID 退出。
- 全 workspace Rust：passed=404 failed=0 ignored=2。
- 仍未完成 6.7：峰值资源测量/进度聚合及按需卸载策略的系统化验收；6.7 不勾。