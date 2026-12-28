import test from "node:test";
import assert from "node:assert/strict";
import {
  createEditorContext,
  isCurrentResponse,
  select,
  switchProject,
  switchView,
} from "../src/editor-context.mjs";

test("view switching and selection never change project or revision facts", () => {
  const initial = createEditorContext({
    projectId: "p1",
    revisionId: "r4",
    revisionNumber: 4,
  });
  const next = switchView(initial, "timeline");
  assert.equal(next.view, "timeline");
  assert.equal(next.projectId, "p1");
  assert.equal(next.revisionId, "r4");
  assert.equal(next.revisionNumber, 4);
  assert.equal(next.generation, initial.generation + 1);
  const selected = select(next, { kind: "scene", sceneId: "scene-1" });
  assert.equal(selected.revisionId, "r4");
  assert.equal(selected.selection.sceneId, "scene-1");
  assert.equal("drafts" in next, false);
});

test("switching project clears stale selection and resets the view", () => {
  const initial = select(
    createEditorContext({
      projectId: "p1",
      revisionId: "r4",
      view: "animation",
    }),
    { kind: "scene", sceneId: "scene-1" },
  );
  const switched = switchProject(initial, {
    projectId: "p2",
    revisionId: "r9",
    revisionNumber: 9,
  });
  assert.equal(switched.projectId, "p2");
  assert.equal(switched.revisionId, "r9");
  assert.equal(switched.view, "brief");
  assert.deepEqual(switched.selection, { kind: "none" });
  assert.equal(switched.generation, initial.generation + 1);
});

test("late responses are rejected after view/project changes", () => {
  const initial = createEditorContext({ projectId: "p1" });
  const pendingGeneration = initial.generation;
  const changed = switchView(initial, "storyboard");
  assert.equal(isCurrentResponse(changed, pendingGeneration), false);
  assert.equal(isCurrentResponse(changed, changed.generation), true);
  assert.equal(
    isCurrentResponse(
      switchProject(changed, { projectId: "p2" }),
      changed.generation,
    ),
    false,
  );
});

test("unsupported views and malformed selections are rejected", () => {
  assert.throws(
    () => switchView(createEditorContext(), "settings"),
    RangeError,
  );
  assert.throws(
    () => select(createEditorContext(), { kind: "object", sceneId: "s1" }),
    TypeError,
  );
});
