# S0 任务判定：G02 1.3 与 GLink 1.7

- 日期：2026-12-15（UTC+08:00）
- 范围：`build-base-v092#1.3`（G02）与 `#1.7`（GLink）
- 结论：两项 OpenSpec 任务验证已通过；未测扩展项保持 `not_run`，不宣称已覆盖。
- 未完成：S0 任务 1.4、1.5、1.6、1.8、1.9 仍未完成，S0 尚未通过，S0.5/S1 未开始。（G01 任务 1.2 的 S0 选择见 `G01-2026-12-15-selection.md`。）

## G02 1.3

验证要求：固定 fixture 与预期帧/样本结果可重复比对，精确模式零非预期帧偏差。

- 固定 fixture：8 个原始 fixture + SHA-256 manifest，测试校验文件大小、hash 和生成器一致性。
- 真实 FFmpeg 探针：CFR 裁剪、AV 同步、VFR 展示映射、Alpha/Rec.709 色彩、2x/0.5x 速度、3 帧转场、concat、损坏输入拒绝、软件/平台编码器时间合同。
- 结果：所有探针通过；CFR 裁剪帧号 10..19；音画偏移 0.000ms；VFR 映射一致；G02 的 4 个 seek 帧一致；软件/平台编码器均为 64 帧身份；损坏输入未误接受。
- 既有 oracle 单测：时间/半开区间/VFR 异常/音画 WAV 等 14 项、帧位编码 2 项、fixture manifest 1 项，共 17 项通过。
- 保留未测项：
  - StreamCopy 精确边界；
  - 长时间片时钟漂移与完整容器矩阵；
  - 高分辨率真实 GPU 编码等价（NVENC 在 64x64 因最小尺寸失败）；
  - 更多 Alpha/位深/跨设备组合与完整异常媒体矩阵。
  这些不阻断 1.3 的 fixture/oracle 判定，转为后续 Base/S1 验收项，不得宣称已通过。

证据目录：

- `experiments/reports/G02-2026-12-15-*.md`（全部 G02 报告）
- `experiments/g02_media/fixtures/manifest.json`

## GLink 1.7

验证要求：隔离夹具覆盖文件类型/字节、取消、超时、签名脱敏、DNS/IP/重定向与 SSRF/超限；失败不登记 ready 资产，生产内网规则不因夹具而开放。

- 独立 crate `experiments/g_link/`，本地 loopback HTTP/HTTPS 服务、测试 CA、注入 DNS 解析器。
- 40 个测试通过：
  - 内容/类型/签名与成功下载：8；
  - 限额/超时/取消/staging 清理：7；
  - scheme/userinfo/SSRF/DNS rebinding/重定向：11；
  - 测试 CA HTTPS 成功与失败关闭：4；
  - URL/脱敏/IP 分类/策略/签名等单测：10。
- `PublicOnly` 与测试专用 `FixtureLoopback` 分离；测试断言失败无 ready 资产；所有样本和 TLS fixture 本地生成，无外网请求。
- 保留未测项：真实公网授权源、OS DNS/代理/系统信任库、压缩解码限额、完整媒体探测、生产 `source.fetch`/DB/UoW 集成。测试 TLS 私钥仅为本地测试数据，不得进入系统/生产信任库。

## 判定口径

- 上述判定只针对 OpenSpec S0 任务行的验证要求；它不表示 Base 完整媒体/直链能力已经交付。
- 未测项不进入发布清单；需要后续 S1/Base 验收继续覆盖。
