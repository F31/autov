# V096-T04 同名异内容受信导入实测（2026-12-24）

## 导入

- 第二个 fixture：120×80 PNG，666 bytes
- SHA-256 `886f6a31e45e0a27e5c3cf0cf8170a70d2bf97f41f419f85f65fda6705fe55d8`
- 路径：`reports/evidence/2026-12-24-v096-t04-t07/same-name/trusted-import-fixture.png`
- 用户在真实交互式终端输入 `CONFIRM` 后生成：
  - plan `plan-882dd569cd3c157f2fcafdf8`，purpose import、operation_kind import，canonical hash `882dd569…006f`
  - job `job-6f7f1293b6416573d16a0993`
  - state succeeded，terminal_reason completed
  - import `import-6735ed5a606c46e7693e1c99`
  - asset `asset-1e552ce154ced7a7700f7bc8`（workspace scope）
  - original_name `trusted-import-fixture.png`，media png，666 bytes
  - rights status declared（access/use confirmed；commercial/distribution/attribution unknown）
  - representations：original hash 886f… + thumbnail artifact-7472bf8cce4ecba94cecc7e2 hash 2404b5273a1fa317a4b4439ee96781deea63a4a5e98b266c0645e6563561f2a8

## 与第一个同名 asset 对比

| | asset-28b8… | asset-1e55… |
|---|---|---|
| original_name | trusted-import-fixture.png | trusted-import-fixture.png |
| content_hash | cec48ba2…7ec99 | 886f6a31…e55d8 |
| byte_len | 600 | 666 |
| declarant | lead synthetic fixture (no third-party content) | lead synthetic same-name fixture (no third-party content) |
| usages | 1（rev-908…2 / scene-t07-asset / layer-t07-image / image_layer） | **0** |
| relations | — | [] |

- `asset search --project r4-t03-recycle-ui --query trusted-import-fixture.png` 返回 **2 条 workspace-scope asset**；两者均 `available=true`，但只有旧 asset 有既有项目 usage。
- DB `content_asset_usages`：旧 asset 1 条，**新 asset 0 条**；新 asset 没有被自动 attach/串用。
- project 搜索可见两个同名 asset，是 workspace 共享库的正常可见性；不是项目引用关系。

## GC preview 快照（未执行 GC）

- preview_hash `7196873affde8d2a374b4d86b6b0493f8e9ceaa4e0c9a550f35ad7bd08712196`
- root_hashes **9**；**同时包含**旧 original cec48… 与新 original 886f…
- candidate_blobs **5**（包含派生 thumbnail 等，不含这两个 original hash）
- 这说明同名导入后两份 original 都在保留根里

## 结论

**同名异内容：通过本切片证据** — 两个同名不同内容 asset 为不同 id/hash，新 asset 无 usage，旧 asset usage 不串、GC preview 根集同时保留两者。

**V096-T04 仍整体 partial，未勾 15.4 / 未宣称整体通过：** 清缓存（真实执行 GC）与“完整交付保留根”证据仍未全验；真实 GC execute 需交互式 `autov-approve content-gc` CONFIRM。

## 证据文件

`reports/evidence/2026-12-24-v096-t04-t07/t04-samename-*.out|json|err`，含 start、job wait、import report、asset list/get、project search、usage 对比、GC preview。
- 导入前 DB 快照：`target/t04-samename-before-import.db`（临时，不提交）
