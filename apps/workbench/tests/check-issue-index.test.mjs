import test from "node:test";
import assert from "node:assert/strict";
import { sceneIssueSummary } from "../src/check-issue-index.mjs";

test("scene issue badges only count adopted issues targeting the scene or its layers", () => {
  const checks = {
    issues: [
      {
        severity: "warning",
        target: { kind: "scene", target: { scene_id: "scene-1" } },
      },
      {
        severity: "error",
        target: {
          kind: "layer",
          target: { scene_id: "scene-1", layer_id: "layer-1" },
        },
      },
      {
        severity: "error",
        target: { kind: "scene", target: { scene_id: "scene-2" } },
      },
      {
        severity: "info",
        target: { kind: "project", target: { project_id: "p1" } },
      },
    ],
    draft_issues: [
      {
        severity: "error",
        target: { kind: "scene", target: { scene_id: "scene-1" } },
      },
    ],
  };
  assert.deepEqual(sceneIssueSummary("scene-1", checks), {
    count: 2,
    worstSeverity: "error",
  });
  assert.deepEqual(sceneIssueSummary("scene-2", checks), {
    count: 1,
    worstSeverity: "error",
  });
  assert.deepEqual(sceneIssueSummary("scene-3", checks), {
    count: 0,
    worstSeverity: null,
  });
  assert.deepEqual(sceneIssueSummary("scene-1", null), {
    count: 0,
    worstSeverity: null,
  });
});
