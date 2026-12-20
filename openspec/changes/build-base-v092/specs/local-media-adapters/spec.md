# Spec Delta

## Purpose

限定桌面适配层的媒体只读预览与默认关闭的本地 AI 推理边界，不改变 Core Host 事实或 Base 手工路径。

## ADDED Requirements

### Requirement: 受控真实媒体预览
Tauri 桌面壳 SHALL 只以只读 `autov-media` 协议提供受管 blob 的受控媒体预览；MUST 仅接受 64 位小写 content hash、canonical 根内 `.autov/blobs` 普通文件、魔数白名单 PNG/JPEG/GIF/WebP/MP4/WebM，并执行图片 16 MiB、视频 512 MiB、分块 8 MiB 的限制；MUST NOT 开放任意路径、写入、SVG/活动内容或 asset protocol。

#### Scenario: 真实媒体与越界拒绝
- **GIVEN** 工作区 blob 中存在真实 PNG/MP4 内容，以及一个试图访问 `.autov/autov.db` 的请求
- **WHEN** 桌面 webview 通过 `autov-media` 请求内容
- **THEN** 合法内容以嗅探出的 Content-Type 返回，视频支持受限 Range
- **AND** 非 64 位 hash、路径穿越、SVG 与非法方法被拒绝

### Requirement: 默认关闭的本地 OpenAI 兼容推理合同
本地 AI 适配器 SHALL 默认关闭，只接受用户显式保存的 `http://127.0.0.1` 或 `http://localhost` OpenAI 兼容端点；MUST 在未启用时不发任何推理请求，MUST NOT 内置远程目的地、密钥、自动模型下载或生产 Job 写入；请求失败/超时/空响应必须返回显式错误，确认内容不授予外发、付费或 Revision 写权限。

#### Scenario: 未配置不调用且远程端点被拒绝
- **GIVEN** 默认设置或用户填写非回环端点
- **WHEN** 用户未启用或尝试保存远程端点
- **THEN** 设置保持关闭/无效且不产生推理请求
- **AND** 只有显式启用的本地兼容端点可收到 `/chat/completions` 请求
