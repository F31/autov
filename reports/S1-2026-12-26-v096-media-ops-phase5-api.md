# 6.3 `media.ops` Phase 5 Host API（2026-12-27）

## 已完成

### Core use case

新增：

```rust
pub fn create_media_op_plan(
    uow: &mut dyn UnitOfWork,
    workspace_id: &WorkspaceId,
    request: &MediaOpRequest,
) -> CoreResult<PlanEnvelope>
```

它调用 `compile_media_op(...)` 并 `create_plan` 持久化。

### Host API

- 新请求：
  ```rust
  CreateMediaOpPlanRequest { request: MediaOpRequest }
  ```
- `HostRequest::CreateMediaOpPlan(CreateMediaOpPlanRequest)`
- app service handler：
  ```rust
  HostRequest::CreateMediaOpPlan(request) => {
      let mut uow = self.open_uow()?;
      Ok(HostResponse::Plan(plan::create_media_op_plan(
          &mut uow,
          &self.workspace_id,
          &request.request,
      )?))
  }
  ```

## 验证

- `cargo check --locked --release --workspace --all-targets`：通过
- `autov-contracts` 全部测试：通过
- `compiler_contract`：**14 passed**
- release full workspace：**475 passed / 0 failed / 2 ignored**
- OpenSpec strict：**8 passed / 0 failed**
- architecture dependency / constraint gates：通过

## 尚未完成

- 尚无 CLI/审批专用命令入口（Host API contract 已可用）
- Production compiler 仍不自动生成多节点 MediaOp graph
- decode 目录输出 artifact/manifest 未定义
- 真实 worker 对 overlay/subtitle/concat/transition/decode 的 E2E 仍待补
- MediaOp 受控阶段进度/取消专项测试仍待补
