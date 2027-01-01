# 13.3 共享前置 API 的保守拒绝路径（partial）

> 状态说明（2027-01-01）：本文件是 13.3 子审计的历史记录；文中“尚未完成/不勾选”描述当时状态。最终 Base 验收与架构取舍见 [13.3 最终验收汇总](S1-2027-01-01-v096-prerequisite-13.3-final-acceptance.md)。
## 新增验证

扩展 Host 测试 `compile_revision_prerequisites_reads_pinned_reviewed_recipe`：

1. **Revision 无 Recipe pin**
   - 对固定 Recipe 之前的初始 Revision 调用
     `CompileRevisionPrerequisites`；
   - 返回 `RevisionPrerequisites { revision_id, recipes: [] }`；
   - 不产生伪前置/伪共享节点。
2. **权限域不匹配**
   - 请求使用 `foreign-workspace`，目标项目属于 default workspace；
   - 返回 `ErrorCode::WorkspaceMismatch`。
3. **Plan 选择未知 Recipe**
   - `CreateRevisionPrerequisitePlan` 指定 `recipe.missing`；
   - 返回 `ErrorCode::NotFound`。
4. **Plan 选择未知节点**
   - recipe_id/version 正确，但 node_id 不在编译结果中；
   - 返回 `ErrorCode::NotFound`。
5. **被篡改/悬空的 Recipe pin**
   - 读取固定 Recipe 后的 Revision，构造一个新 Revision：
     - 新 revision_id / revision_number；
     - 保留 Recipe pin，但改写 content_hash；
   - 写入 SQLite Revision 存储后调用 `CompileRevisionPrerequisites`；
   - 因 pin.matches(document) 失败返回 `ErrorCode::ValidationFailed`；
   - 不加载被篡改 Recipe 的前置声明、不产生共享结果。

## 实测

- `cargo test --locked --release -p autov-app --test component_pack_contract compile_revision_prerequisites_reads_pinned_reviewed_recipe`：
  **1 passed**（0.13s）；
- workspace `cargo check --locked --release --workspace --all-targets`：通过。
- 未新增表、依赖、权限、Host API 或 MCP/CLI 工具。

## 尚未完成（13.3 不勾选）

- 非 MediaProbe / 不可执行共享节点的 Plan 编译拒绝测试；
- 未安装 provider 的共享前置 Plan 拒绝测试；
- 两条分支在同一 Plan/Job 中真实消费共享输出；
- 跨 Plan Content/缓存复用与共享前后 Plan hash 一致的真实验证；
- V09-T07/T09 与 M1 完整证据。
