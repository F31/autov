# V096-T01 真实桌面磁盘满注入尝试（2026-12-24）

## 结论

**仍未运行真实桌面磁盘满故障注入；V096-T01 保持部分证据，不通过。**

本轮尝试了 3 条隔离环境路径，均被当前非管理员 Windows 会话或 Windows/WSL 文件系统锁限制阻挡；没有改动 demo 数据或产品源码，也没有把合成 ENOSPC / 权限拒写冒充真实磁盘满。

## 尝试与结果

1. **Windows diskpart 小 VHD**
   - 当前会话 `ADMIN=False`（BUILTIN\Administrators 为 deny only）。
   - `diskpart create vdisk` 退出码为空、日志 0 字节、未产生 VHD；无法挂载/格式化隔离小卷。
   - `fsutil`/NTFS 配额同样需要提权，未修改主盘容量。
2. **WSL2 48MB ext4 loop + `\\wsl.localhost` UNC**
   - WSL root 成功创建 48MB ext4（无 root 保留），挂 `/mnt/t01`，复制 0.8MB demo workspace 到隔离卷。
   - Windows 可访问 UNC，但启动隔离 Host 时报 `lock host lock file: 函数不正确。(os error 1)`，进程退出；WSL2 9p 不支持 Host 所需文件锁，无法进入桌面保存路径。
3. **WSL Samba（SMB 替代通道）**
   - 安装 Samba，绑定 `172.17.0.1:1445`，`smbclient //172.17.0.1/autovt01 -p 1445 -U "jinfeng105%autovt01" -c ls` 成功列出隔离卷。
   - Windows `net use \\172.17.0.1\autovt01 ... /TCPPORT:1445 /TRANSPORT:TCP` → System error 64；`\\172.17.0.1@1445\autovt01` → error 58。
   - Windows 本地 TCP relay 绑定 `127.0.0.2:445` → EACCES（445 被 System 独占）；`netsh portproxy` 需管理员被拒。
   - 无法让 Windows Desktop 访问该卷，因此未运行真实磁盘满。

## 清理 / 恢复

- 停止 Samba、卸载 `/mnt/t01`（已确认卸载）、关闭测试进程。
- 恢复 demo Host **16352** / desktop **39748**；CDP 状态 dark / 时间轴 / 1280。
- 测试文件均在 `target/t01-disk-full` 等 target 下，未写主 workspace 或 Git。
- 安装过 WSL Samba/smbclient 仅测试环境副作用，不影响产品构建。

## 解除条件

需要以下任一条件才能继续：

- 在管理员终端允许创建/挂载小 VHD 或设置真实卷配额；或
- 提供一个容量受限且支持 Windows 文件锁的隔离卷；或
- 用户运行受信的故障注入环境。

完成后需验证：草稿保存返回真实 ENOSPC → 输入保留/恢复副本 → 释放空间后同键保存成功 → 重启后恢复且未部分提交。当前全部 not_run。


后续（2026-12-24）：管理员 VHD 成功后已通过真实 ENOSPC 测试；见 [T01 通过回执](S1-2026-12-24-v096-t01-disk-full-pass.md)。
