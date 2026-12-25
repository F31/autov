# 5.6 pack document pin upgrade use case（2026-12-25，partial）

- contract: UpgradePackRequest {project_id, base_revision_id, idempotency_key, kind, pack_id, to_version, actor}; UpgradePackResult {project/revision ids, number, digest, previous_pin Option, new_pin}.
- core `pack_documents::upgrade_pack_document`:
  - idempotency key/actor/to_version validation
  - load project/base revision; require head CAS
  - existing previous pin (same kind+pack) validated against stored document
  - load target RegisteredPackDocument; validate; replace pin in sorted revision pin list; create new Revision (same composition/adopted artifacts), digest/idempotency/CAS/content usage
  - replay returns same revision; stale base RevisionConflict
  - if no previous pin, binds first pin (explicit adoption)
- integration test project_revision_contract::scenario_kit_upgrade_replaces_revision_pin_and_preserves_old_revision:
  - register ScenarioKit 1.0 and1.1 → initial bind → upgrade to1.1
  - old revision remains1.0; new revision pins1.1; previous_pin tracked; replay same id; stale base conflict
- full workspace Rust passed=415 failed=0 ignored=2；sqlite_storage 26 passed.
- **仍缺**：Host/CLI UpgradePack mapping、Compiler/Plan 消费 pinned Template/Brand/ScenarioKit、完整四类结构与许可 diff 展示、ScenarioKit 引用目标存在/权限、许可/SBOM。5.6 不勾。