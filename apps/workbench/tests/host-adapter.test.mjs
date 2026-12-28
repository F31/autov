import test from "node:test";
import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import {
  HostContractError,
  HostUnavailableError,
  loadWorkbench,
} from "../src/host-adapter.mjs";

test("projects and revisions come only from the Host bridge", async () => {
  const bridge = {
    async listProjects() {
      return {
        projects: [
          {
            project: {
              project_id: "dynamic-project",
              name: "动态项目",
              head_revision_id: "r7",
              head_revision_number: 7,
            },
            draft_summary: { draft_count: 2 },
            resume_position: {
              project_id: "dynamic-project",
              actor_id: "alice",
              revision_id: "r7",
              view: "timeline",
              selection: {
                kind: "clip",
                track_id: "track-1",
                clip_id: "clip-1",
              },
              playhead: { ticks: 1500, timebase_num: 1, timebase_den: 1000 },
              updated_at_ms: 1700000000000,
            },
          },
        ],
      };
    },
  };
  const projects = await loadWorkbench(bridge, "alice");
  assert.equal(projects.length, 1);
  assert.equal(projects[0].name, "动态项目");
  assert.equal(projects[0].revisionId, "r7");
  assert.equal(projects[0].revisionNumber, 7);
  assert.equal(projects[0].draftSummary.draft_count, 2);
  assert.deepEqual(projects[0].resumePosition, {
    revisionId: "r7",
    view: "timeline",
    selection: { kind: "clip", trackId: "track-1", clipId: "clip-1" },
    playheadMs: 1500,
    updatedAtMs: 1700000000000,
  });
});

test("missing bridge or malformed response never falls back to sample data", async () => {
  await assert.rejects(
    () => loadWorkbench(null, "alice"),
    HostUnavailableError,
  );
  await assert.rejects(
    () =>
      loadWorkbench(
        {
          async listProjects() {
            return { projects: "not-a-list" };
          },
        },
        "alice",
      ),
    HostContractError,
  );
  const projects = await loadWorkbench(
    {
      async listProjects() {
        return { projects: [] };
      },
    },
    "alice",
  );
  assert.deepEqual(projects, []);
});

test("workbench sources do not embed static demo projects or inline copy", async () => {
  const app = await readFile(
    new URL("../src/app.mjs", import.meta.url),
    "utf8",
  );
  const html = await readFile(
    new URL("../index.html", import.meta.url),
    "utf8",
  );
  assert.equal(app.includes("AI 服务器"), false);
  assert.equal(html.includes("AI 服务器"), false);
  assert.equal(html.includes("项目技术解说"), false);
  assert.equal(app.includes("innerHTML"), false);
});
