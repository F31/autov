import test from "node:test";
import assert from "node:assert/strict";
import { t } from "../src/i18n.mjs";
import {
  aspectRatioLabel,
  clipDisplayLabel,
  errorDisplay,
  formatDuration,
  formatTimecode,
  jobDisplayTitle,
  jobStateLabel,
  layerDisplayLabel,
  looksLikeRawId,
  rawIdShort,
  sceneDisplayTitle,
  sceneRangeMs,
  sceneSummary,
  shotNumber,
  trackDisplayLabel,
} from "../src/presentation.mjs";

const en = (key, params) => t("en", key, params);
const fixed = (ticks) => ({
  kind: "fixed",
  duration: { ticks, timebase_num: 1, timebase_den: 1 },
});

test("scene titles prefer readable text content and fall back to numbered shots", () => {
  const scene = {
    id: "scene-1797822507658-1",
    layers: [
      { id: "layer-1", content: { kind: "rect" } },
      {
        id: "layer-2",
        content: { kind: "text", text: "  GPU 与 HBM 如何协同？  " },
      },
    ],
    duration: fixed(8),
  };
  assert.equal(sceneDisplayTitle(scene, 1), "GPU 与 HBM 如何协同？");
  assert.equal(sceneDisplayTitle(scene, 2, en), "GPU 与 HBM 如何协同？");
  const empty = {
    id: "scene-2",
    layers: [{ id: "layer-1", content: { kind: "text", text: "   " } }],
  };
  assert.equal(sceneDisplayTitle(empty, 3), "镜头 3");
  assert.equal(sceneDisplayTitle(empty, 3, en), "Shot 3");
  assert.equal(sceneDisplayTitle(null, 0), "镜头 1");
});

test("scene titles truncate long narration and never leak raw scene ids", () => {
  const longText =
    "这是一段非常非常长的口播文本，用来验证标题截断以及不会直接把内部场景编号展示给用户。";
  const title = sceneDisplayTitle(
    { id: "scene-1", layers: [{ content: { kind: "text", text: longText } }] },
    1,
  );
  assert.equal(title.length, 17);
  assert.equal(title.endsWith("…"), true);
  assert.equal(title.includes("scene-1"), false);
});

test("scene summary combines layer count with an honest duration", () => {
  const scene = { layers: [{}, {}], duration: fixed(7.5) };
  assert.equal(sceneSummary(scene), "2 个图层 · 7.5 秒");
  assert.equal(sceneSummary(scene, en), "2 layers · 7.5s");
  assert.equal(
    sceneSummary({ layers: [], duration: { kind: "auto" } }),
    "0 个图层 · 时长未知",
  );
  assert.equal(formatDuration(undefined), "时长未知");
  assert.equal(formatDuration(3), "3.0 秒");
});

test("track and clip labels are localized and hide machine identifiers", () => {
  assert.equal(
    trackDisplayLabel({ id: "acceptance-audio", kind: "audio" }),
    "旁白轨",
  );
  assert.equal(trackDisplayLabel("caption"), "字幕轨");
  assert.equal(trackDisplayLabel("scene", en), "Visual track");
  assert.equal(trackDisplayLabel({ kind: "overlay" }), "叠加轨");
  assert.equal(trackDisplayLabel({ kind: "unknown-kind" }), "轨道");
  assert.equal(clipDisplayLabel({ kind: "gap" }), "间隔");
  assert.equal(
    clipDisplayLabel({ id: "clip-1", label: "scene-1797822507658-1" }, 2),
    "片段 2",
  );
  assert.equal(
    clipDisplayLabel({ id: "clip-1", label: "口播片段" }),
    "口播片段",
  );
  assert.equal(
    clipDisplayLabel({ id: "clip-2", label: "clip-2" }, 4, en),
    "Clip 4",
  );
  assert.equal(looksLikeRawId("scene-1"), true);
  assert.equal(looksLikeRawId("镜头 1"), false);
});

test("layer labels prefer short text content and named layers for shapes and empty text", () => {
  assert.equal(
    layerDisplayLabel(
      { id: "layer-1", content: { kind: "text", text: "GPU 与 HBM 如何协同" } },
      1,
    ),
    "GPU 与 HBM 如何…",
  );
  assert.equal(
    layerDisplayLabel(
      { id: "layer-2", content: { kind: "text", text: "  " } },
      2,
    ),
    "文本层 2",
  );
  assert.equal(
    layerDisplayLabel({ id: "layer-3", content: { kind: "rect" } }, 3, en),
    "Shape layer 3",
  );
  assert.equal(
    layerDisplayLabel({ id: "layer-4", content: { kind: "image" } }, 4),
    "图像层 4",
  );
  assert.equal(
    layerDisplayLabel({ id: "layer-5", content: { kind: "mystery" } }, 1),
    "图层 1",
  );
  assert.equal(
    layerDisplayLabel({ id: "layer-6", content: { kind: "rect" } }, 0),
    "形状层 1",
  );
});

test("job titles and state labels stay readable", () => {
  assert.equal(
    jobDisplayTitle({ kind: "operation", job_id: "job-2a2185aa" }, "宣传片"),
    "宣传片 · 操作任务",
  );
  assert.equal(jobDisplayTitle({ kind: "production" }, null), "生产任务");
  assert.equal(jobDisplayTitle({ kind: "mystery" }, null, en), "Job");
  assert.equal(jobStateLabel("succeeded"), "已成功");
  assert.equal(jobStateLabel("running", en), "Running");
  assert.equal(jobStateLabel("exploded"), "未知状态");
});

test("timecode and short identifiers are formatted deterministically", () => {
  assert.equal(formatTimecode(0), "00:00.0");
  assert.equal(formatTimecode(4500), "00:04.5");
  assert.equal(formatTimecode(65000), "01:05.0");
  assert.equal(formatTimecode(-10), "00:00.0");
  assert.equal(formatTimecode(Number.NaN), "00:00.0");
  assert.equal(rawIdShort("job-2a2185aab6"), "job-2a21…");
  assert.equal(rawIdShort("short"), "short");
  assert.equal(rawIdShort(""), "");
});

test("shot ranges, numbers and canvas aspect ratios are derived from real specs", () => {
  const scenes = [
    { id: "scene-1", duration: fixed(5) },
    { id: "scene-2", duration: fixed(12.5) },
    { id: "scene-3", duration: { kind: "auto" } },
  ];
  assert.deepEqual(sceneRangeMs(scenes, "scene-1"), {
    startMs: 0,
    endMs: 5000,
  });
  assert.deepEqual(sceneRangeMs(scenes, "scene-2"), {
    startMs: 5000,
    endMs: 17500,
  });
  assert.deepEqual(sceneRangeMs(scenes, "scene-3"), {
    startMs: 17500,
    endMs: null,
  });
  assert.equal(sceneRangeMs(scenes, "scene-missing"), null);
  assert.equal(
    sceneRangeMs([null, { id: "scene-x", duration: fixed(2) }], "scene-x"),
    null,
  );
  assert.equal(sceneRangeMs(scenes.slice(0, 2), "scene-2").endMs, 17500);
  assert.equal(shotNumber(1), "01");
  assert.equal(shotNumber(12), "12");
  assert.equal(shotNumber(0), "01");
  assert.equal(aspectRatioLabel({ width: 1920, height: 1080 }), "16:9");
  assert.equal(aspectRatioLabel({ width: 1080, height: 1920 }), "9:16");
  assert.equal(aspectRatioLabel({ width: 1000, height: 500 }), "2:1");
  assert.equal(aspectRatioLabel({ width: 0, height: 1080 }), null);
  assert.equal(aspectRatioLabel(null), null);
});

test("errorDisplay localizes known domain errors and keeps raw details for the technical fold", () => {
  const changed = errorDisplay({
    code: "revision_conflict",
    message: "head_revision changed",
  });
  assert.equal(changed.key, "errors.exportHeadChanged");
  assert.equal(changed.message, "版本已变化，请重新选择导出版本");
  assert.equal(changed.code, "revision_conflict");
  assert.equal(changed.detail, "head_revision changed");

  const reason = errorDisplay(
    { details: { reason: "asset_access_revoked" } },
    en,
  );
  assert.equal(reason.key, "errors.assetRevoked");
  assert.equal(
    reason.message,
    "Asset access was revoked; replace or re-authorize the asset",
  );
  assert.equal(reason.detail, null);

  const renderer = errorDisplay(
    new Error(
      "the M0 2D scene renderer does not draw overlay/caption/audio tracks yet; remove them before export",
    ),
  );
  assert.equal(renderer.key, "errors.rendererTrackUnsupported");
  assert.equal(renderer.detail.includes("M0 2D scene renderer"), true);

  const validation = errorDisplay({
    code: "validation_failed",
    message: "fps must be positive",
  });
  assert.equal(validation.key, "errors.validation");

  const unknown = errorDisplay("socket hang up");
  assert.equal(unknown.key, "errors.generic");
  assert.equal(unknown.message, "操作失败，请根据错误详情重试");
  assert.equal(unknown.detail, "socket hang up");
  assert.equal(errorDisplay(null).detail, null);
});
