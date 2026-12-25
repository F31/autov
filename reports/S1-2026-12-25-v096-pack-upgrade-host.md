# 5.6 pack upgrade Host/CLI 映射（2026-12-25，partial）

- HOST_PROTOCOL_VERSION 23→24。
- HostRequest::UpgradePack(UpgradePackRequest) / HostResponse::PackUpgraded(UpgradePackResult)。
- service dispatch 调 pack_documents::upgrade_pack_document（core test 已覆盖 bind/upgrade/旧 revision pin/replay/stale CAS）。
- autov CLI `pack upgrade`：--project --kind template|brand|scenario-kit --pack --to [--base] [--key] [--actor]；默认 base=ProjectGet.head_revision_id、key 由 project/kind/pack/version/base/actor 派生。
- 全 workspace Rust passed=415 failed=0 ignored=2。

**仍未完成**：Compiler/Plan 实际消费 pinned Template/Brand/ScenarioKit、UpgradePack 全类型结构 diff 展示、ScenarioKit引用存在性/权限、许可/SBOM；host UpgradePack 尚无专门集成测试。5.6 不勾。