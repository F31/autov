import test from "node:test";
import assert from "node:assert/strict";
import { inverseTimelineCommands } from "../src/history-commands.mjs";

const rt = (ticks, den = 1) => ({ ticks, timebase_num: 1, timebase_den: den });

function composition() {
  const item = {
    id: "clip-1",
    source: { kind: "scene", scene_id: "scene-1" },
    start: rt(1500, 1000),
    duration: rt(2250, 1000),
    source_range: { start: rt(250, 1000), end: rt(1750, 1000) },
  };
  return {
    tracks: [
      {
        id: "audio-1",
        kind: "audio",
        z_order: 0,
        muted: true,
        locked: false,
        items: [item],
      },
    ],
  };
}

test("inverseTimelineCommands restores prior timing, source range and flags", () => {
  const comp = composition();
  assert.deepEqual(
    inverseTimelineCommands(
      [
        {
          command: "set_track_item_timing",
          track_id: "audio-1",
          item_id: "clip-1",
          start: rt(2000, 1000),
          duration: rt(2250, 1000),
        },
      ],
      comp,
    ),
    [
      {
        command: "set_track_item_timing",
        track_id: "audio-1",
        item_id: "clip-1",
        start: rt(1500, 1000),
        duration: rt(2250, 1000),
      },
    ],
  );
  assert.deepEqual(
    inverseTimelineCommands(
      [
        {
          command: "set_track_item_source_range",
          track_id: "audio-1",
          item_id: "clip-1",
          source_range: { start: rt(0, 1000), end: rt(1000, 1000) },
        },
      ],
      comp,
    )[0].source_range,
    { start: rt(250, 1000), end: rt(1750, 1000) },
  );
  const cleared = composition();
  cleared.tracks[0].items[0].source_range = null;
  assert.deepEqual(
    inverseTimelineCommands(
      [
        {
          command: "set_track_item_source_range",
          track_id: "audio-1",
          item_id: "clip-1",
          source_range: { start: rt(0, 1000), end: rt(1000, 1000) },
        },
      ],
      cleared,
    )[0].source_range,
    null,
  );
  assert.deepEqual(
    inverseTimelineCommands(
      [
        {
          command: "set_track_flags",
          track_id: "audio-1",
          muted: false,
          locked: true,
        },
      ],
      comp,
    ),
    [
      {
        command: "set_track_flags",
        track_id: "audio-1",
        muted: true,
        locked: false,
      },
    ],
  );
});

test("inverseTimelineCommands reverses add/remove track and track item commands", () => {
  const comp = composition();
  assert.deepEqual(
    inverseTimelineCommands(
      [{ command: "add_track", track: { id: "caption-1" } }],
      comp,
    ),
    [{ command: "remove_track", track_id: "caption-1" }],
  );
  assert.deepEqual(
    inverseTimelineCommands(
      [{ command: "remove_track", track_id: "audio-1" }],
      comp,
    ),
    [{ command: "add_track", track: comp.tracks[0] }],
  );
  assert.deepEqual(
    inverseTimelineCommands(
      [
        {
          command: "add_track_item",
          track_id: "audio-1",
          item: { id: "clip-2" },
        },
      ],
      comp,
    ),
    [{ command: "remove_track_item", track_id: "audio-1", item_id: "clip-2" }],
  );
  assert.deepEqual(
    inverseTimelineCommands(
      [
        {
          command: "remove_track_item",
          track_id: "audio-1",
          item_id: "clip-1",
        },
      ],
      comp,
    ),
    [
      {
        command: "add_track_item",
        track_id: "audio-1",
        item: comp.tracks[0].items[0],
      },
    ],
  );
});

test("inverseTimelineCommands refuses unsupported, multi-command or missing-target edits", () => {
  const comp = composition();
  assert.equal(
    inverseTimelineCommands([{ command: "set_layer_text" }], comp),
    null,
  );
  assert.equal(inverseTimelineCommands([], comp), null);
  assert.equal(
    inverseTimelineCommands(
      [
        { command: "add_track", track: { id: "a" } },
        { command: "add_track", track: { id: "b" } },
      ],
      comp,
    ),
    null,
  );
  assert.equal(
    inverseTimelineCommands(
      [
        {
          command: "set_track_item_timing",
          track_id: "missing",
          item_id: "clip-1",
          start: rt(0),
          duration: rt(1),
        },
      ],
      comp,
    ),
    null,
  );
  assert.equal(
    inverseTimelineCommands(
      [{ command: "remove_track", track_id: "missing" }],
      comp,
    ),
    null,
  );
  assert.equal(
    inverseTimelineCommands(
      [
        {
          command: "set_track_flags",
          track_id: "missing",
          muted: false,
          locked: false,
        },
      ],
      comp,
    ),
    null,
  );
});

function richComposition() {
  return {
    scenes: [
      {
        id: "scene-1",
        duration: { kind: "fixed", duration: rt(5000, 1000) },
        layers: [
          {
            id: "layer-1",
            opacity: 0.5,
            transform: {
              x: 1,
              y: 2,
              scale_x: 1.5,
              scale_y: 1.5,
              rotation_deg: 30,
            },
            content: {
              kind: "text",
              text: "Old text",
              font_family: "Microsoft YaHei",
              font_size: 42,
            },
          },
        ],
        animations: [
          {
            id: "anim-1",
            target_id: "layer-1",
            property: "opacity",
            keyframes: [
              { time: rt(0, 1000), value: 0.2 },
              { time: rt(1000, 1000), value: 0.9 },
            ],
          },
        ],
      },
    ],
    primary_scene_track: {
      id: "primary",
      placement: {
        mode: "sequential",
        ordered_refs: ["scene-1"],
        constraints: [],
      },
    },
    tracks: [],
  };
}

test("inverseTimelineCommands restores previous layer, scene duration and placement edits", () => {
  const comp = richComposition();
  assert.deepEqual(
    inverseTimelineCommands(
      [
        {
          command: "set_layer_text",
          scene_id: "scene-1",
          layer_id: "layer-1",
          text: "New text",
        },
      ],
      comp,
    ),
    [
      {
        command: "set_layer_text",
        scene_id: "scene-1",
        layer_id: "layer-1",
        text: "Old text",
      },
    ],
  );
  assert.deepEqual(
    inverseTimelineCommands(
      [
        {
          command: "set_scene_duration",
          scene_id: "scene-1",
          duration: rt(1000, 1000),
        },
      ],
      comp,
    ),
    [
      {
        command: "set_scene_duration",
        scene_id: "scene-1",
        duration: rt(5000, 1000),
      },
    ],
  );
  assert.deepEqual(
    inverseTimelineCommands(
      [
        {
          command: "set_layer_opacity",
          scene_id: "scene-1",
          layer_id: "layer-1",
          opacity: 0.2,
        },
      ],
      comp,
    )[0].opacity,
    0.5,
  );
  assert.deepEqual(
    inverseTimelineCommands(
      [
        {
          command: "set_layer_transform",
          scene_id: "scene-1",
          layer_id: "layer-1",
          transform: { x: 0, y: 0, scale_x: 1, scale_y: 1, rotation_deg: 0 },
        },
      ],
      comp,
    )[0].transform,
    comp.scenes[0].layers[0].transform,
  );
  assert.deepEqual(
    inverseTimelineCommands(
      [
        {
          command: "set_primary_placement",
          placement: { mode: "sequential", ordered_refs: [], constraints: [] },
        },
      ],
      comp,
    )[0].placement,
    comp.primary_scene_track.placement,
  );

  const auto = richComposition();
  auto.scenes[0].duration = { kind: "auto", min: null, max: null };
  assert.equal(
    inverseTimelineCommands(
      [
        {
          command: "set_scene_duration",
          scene_id: "scene-1",
          duration: rt(1000, 1000),
        },
      ],
      auto,
    ),
    null,
  );
});

test("inverseTimelineCommands reverses layer and animation add/remove with full snapshots", () => {
  const comp = richComposition();
  assert.deepEqual(
    inverseTimelineCommands(
      [
        {
          command: "add_layer",
          scene_id: "scene-1",
          layer: { id: "layer-2" },
        },
      ],
      comp,
    ),
    [{ command: "remove_layer", scene_id: "scene-1", layer_id: "layer-2" }],
  );
  assert.deepEqual(
    inverseTimelineCommands(
      [
        {
          command: "remove_layer",
          scene_id: "scene-1",
          layer_id: "layer-1",
        },
      ],
      comp,
    ),
    [
      {
        command: "add_layer",
        scene_id: "scene-1",
        layer: comp.scenes[0].layers[0],
      },
    ],
  );
  assert.deepEqual(
    inverseTimelineCommands(
      [
        {
          command: "add_animation",
          scene_id: "scene-1",
          animation: { id: "anim-2" },
        },
      ],
      comp,
    ),
    [
      {
        command: "remove_animation",
        scene_id: "scene-1",
        animation_id: "anim-2",
      },
    ],
  );
  assert.deepEqual(
    inverseTimelineCommands(
      [
        {
          command: "remove_animation",
          scene_id: "scene-1",
          animation_id: "anim-1",
        },
      ],
      comp,
    ),
    [
      {
        command: "add_animation",
        scene_id: "scene-1",
        animation: comp.scenes[0].animations[0],
      },
    ],
  );
  assert.equal(
    inverseTimelineCommands(
      [
        {
          command: "remove_layer",
          scene_id: "scene-1",
          layer_id: "missing",
        },
      ],
      comp,
    ),
    null,
  );
  assert.equal(
    inverseTimelineCommands(
      [
        {
          command: "remove_animation",
          scene_id: "scene-1",
          animation_id: "missing",
        },
      ],
      comp,
    ),
    null,
  );
});

test("inverseTimelineCommands reverses add_scene batches and restores removed scene contents", () => {
  const comp = richComposition();
  const previous = comp.primary_scene_track.placement;
  const next = {
    mode: "sequential",
    ordered_refs: ["scene-1", "scene-2"],
    constraints: [],
  };
  assert.deepEqual(
    inverseTimelineCommands(
      [
        { command: "add_scene", scene_id: "scene-2", duration: rt(5) },
        { command: "set_primary_placement", placement: next },
      ],
      comp,
    ),
    [{ command: "remove_scene", scene_id: "scene-2" }],
  );
  assert.deepEqual(
    inverseTimelineCommands(
      [
        { command: "add_scene", scene_id: "scene-2", duration: rt(5) },
        {
          command: "set_primary_placement",
          placement: {
            mode: "sequential",
            ordered_refs: ["scene-2", "scene-1"],
            constraints: [],
          },
        },
      ],
      comp,
    ),
    null,
  );

  const empty = richComposition();
  empty.scenes.push({
    id: "scene-2",
    duration: { kind: "fixed", duration: rt(5000, 1000) },
    layers: [],
    animations: [],
  });
  empty.primary_scene_track.placement = {
    mode: "sequential",
    ordered_refs: ["scene-1", "scene-2"],
    constraints: [],
  };
  assert.deepEqual(
    inverseTimelineCommands(
      [{ command: "remove_scene", scene_id: "scene-2" }],
      empty,
    ),
    [
      { command: "add_scene", scene_id: "scene-2", duration: rt(5000, 1000) },
      {
        command: "set_primary_placement",
        placement: {
          mode: "sequential",
          ordered_refs: ["scene-1", "scene-2"],
          constraints: [],
        },
      },
    ],
  );
  const restoreScene = inverseTimelineCommands(
    [{ command: "remove_scene", scene_id: "scene-1" }],
    empty,
  );
  assert.equal(restoreScene[0].command, "add_scene");
  assert.equal(restoreScene[1].command, "add_layer");
  assert.deepEqual(restoreScene[1].layer, empty.scenes[0].layers[0]);
  assert.equal(restoreScene[2].command, "add_animation");
  assert.equal(restoreScene[3].command, "set_primary_placement");
  assert.deepEqual(previous.ordered_refs, ["scene-1"]);
});

test("inverseTimelineCommands restores canvas, image asset and manual lock edits", () => {
  const lock = { scene_id: "scene-1", layer_id: "layer-1", property: "text" };
  const comp = {
    canvas: {
      width: 1920,
      height: 1080,
      background: { r: 1, g: 2, b: 3, a: 255 },
    },
    scenes: [
      {
        id: "scene-1",
        duration: { kind: "fixed", duration: rt(5000, 1000) },
        layers: [
          {
            id: "layer-1",
            opacity: 1,
            transform: { x: 0, y: 0, scale_x: 1, scale_y: 1, rotation_deg: 0 },
            content: {
              kind: "image",
              asset: { asset_id: "asset-1", content_hash: "hash-1" },
            },
          },
        ],
        animations: [],
      },
    ],
    manual_locks: [lock],
    tracks: [],
  };
  assert.deepEqual(
    inverseTimelineCommands(
      [
        {
          command: "set_canvas",
          width: 1080,
          height: 1920,
          background: { r: 0, g: 0, b: 0, a: 255 },
        },
      ],
      comp,
    ),
    [
      {
        command: "set_canvas",
        width: 1920,
        height: 1080,
        background: { r: 1, g: 2, b: 3, a: 255 },
      },
    ],
  );
  assert.deepEqual(
    inverseTimelineCommands(
      [
        {
          command: "set_layer_asset",
          scene_id: "scene-1",
          layer_id: "layer-1",
          asset: { asset_id: "asset-2", content_hash: "hash-2" },
        },
      ],
      comp,
    )[0].asset,
    { asset_id: "asset-1", content_hash: "hash-1" },
  );
  assert.deepEqual(
    inverseTimelineCommands([{ command: "remove_manual_lock", lock }], comp),
    [{ command: "add_manual_lock", lock }],
  );
  assert.deepEqual(
    inverseTimelineCommands([{ command: "add_manual_lock", lock }], comp),
    [{ command: "remove_manual_lock", lock }],
  );
  assert.equal(
    inverseTimelineCommands(
      [
        {
          command: "remove_manual_lock",
          lock: { ...lock, property: "opacity" },
        },
      ],
      comp,
    ),
    null,
  );
});

test("inverseTimelineCommands restores component slot, data, override and style/intent values", () => {
  const comp = {
    components: [
      {
        instance_id: "ci-1",
        scene_id: "scene-1",
        stable_subobject_ids: ["sub-1"],
        slot_values: { title: { kind: "text", text: "Old title" } },
        data_ref: { asset_id: "asset-old", content_hash: "hash-old" },
        style_override: "style-old",
        animation_intent: "intent-old",
        manual_override: {
          "sub-1": {
            text: "Old text",
            opacity: 0.5,
            transform: { x: 1, y: 2, scale_x: 1, scale_y: 1, rotation_deg: 0 },
          },
        },
      },
    ],
  };
  assert.deepEqual(
    inverseTimelineCommands(
      [
        {
          command: "set_component_slot",
          instance_id: "ci-1",
          slot_name: "title",
          value: { kind: "text", text: "New" },
        },
      ],
      comp,
    ),
    [
      {
        command: "set_component_slot",
        instance_id: "ci-1",
        slot_name: "title",
        value: { kind: "text", text: "Old title" },
      },
    ],
  );
  assert.equal(
    inverseTimelineCommands(
      [
        {
          command: "set_component_slot",
          instance_id: "ci-1",
          slot_name: "missing",
          value: { kind: "number", value: 1 },
        },
      ],
      comp,
    ),
    null,
  );
  assert.deepEqual(
    inverseTimelineCommands(
      [
        {
          command: "set_component_data_ref",
          instance_id: "ci-1",
          data_ref: null,
        },
      ],
      comp,
    )[0].data_ref,
    { asset_id: "asset-old", content_hash: "hash-old" },
  );
  assert.deepEqual(
    inverseTimelineCommands(
      [
        {
          command: "set_component_override",
          instance_id: "ci-1",
          subobject_id: "sub-1",
          property: "text",
          value: { kind: "text", text: "New" },
        },
      ],
      comp,
    )[0].value,
    { kind: "text", text: "Old text" },
  );
  assert.equal(
    inverseTimelineCommands(
      [
        {
          command: "set_component_override",
          instance_id: "ci-1",
          subobject_id: "sub-1",
          property: "width",
          value: { kind: "width", width: 3 },
        },
      ],
      comp,
    )[0].command,
    "clear_component_override",
  );
  assert.deepEqual(
    inverseTimelineCommands(
      [
        {
          command: "clear_component_override",
          instance_id: "ci-1",
          subobject_id: "sub-1",
          property: "opacity",
        },
      ],
      comp,
    )[0].value,
    { kind: "opacity", opacity: 0.5 },
  );
  assert.equal(
    inverseTimelineCommands(
      [
        {
          command: "clear_component_override",
          instance_id: "ci-1",
          subobject_id: "sub-1",
          property: "width",
        },
      ],
      comp,
    ),
    null,
  );
  assert.deepEqual(
    inverseTimelineCommands(
      [
        {
          command: "set_component_style_override",
          instance_id: "ci-1",
          style_id: "style-new",
        },
      ],
      comp,
    )[0],
    {
      command: "set_component_style_override",
      instance_id: "ci-1",
      style_id: "style-old",
    },
  );
  assert.deepEqual(
    inverseTimelineCommands(
      [
        {
          command: "clear_component_style_override",
          instance_id: "ci-1",
        },
      ],
      comp,
    )[0],
    {
      command: "set_component_style_override",
      instance_id: "ci-1",
      style_id: "style-old",
    },
  );
  assert.deepEqual(
    inverseTimelineCommands(
      [
        {
          command: "set_component_animation_intent",
          instance_id: "ci-1",
          intent_id: "intent-new",
        },
      ],
      comp,
    )[0],
    {
      command: "set_component_animation_intent",
      instance_id: "ci-1",
      intent_id: "intent-old",
    },
  );
  assert.deepEqual(
    inverseTimelineCommands(
      [
        {
          command: "clear_component_animation_intent",
          instance_id: "ci-1",
        },
      ],
      comp,
    )[0],
    {
      command: "set_component_animation_intent",
      instance_id: "ci-1",
      intent_id: "intent-old",
    },
  );
  const noOverrides = { components: [{ instance_id: "ci-2" }] };
  assert.deepEqual(
    inverseTimelineCommands(
      [
        {
          command: "set_component_style_override",
          instance_id: "ci-2",
          style_id: "x",
        },
      ],
      noOverrides,
    )[0],
    { command: "clear_component_style_override", instance_id: "ci-2" },
  );
  assert.equal(
    inverseTimelineCommands(
      [
        {
          command: "clear_component_style_override",
          instance_id: "ci-2",
        },
      ],
      noOverrides,
    ),
    null,
  );
  assert.deepEqual(
    inverseTimelineCommands(
      [
        {
          command: "instantiate_component",
          instance: { instance_id: "ci-1" },
        },
      ],
      comp,
    ),
    [{ command: "remove_component_instance", instance_id: "ci-1" }],
  );
  assert.equal(
    inverseTimelineCommands(
      [{ command: "instantiate_component", instance: {} }],
      comp,
    ),
    null,
  );
  assert.equal(
    inverseTimelineCommands(
      [{ command: "detach_component", instance_id: "ci-1" }],
      comp,
    ),
    null,
  );
});

test("inverseTimelineCommands restores overlay clip, role and removes added overlay", () => {
  const comp = richComposition();
  const layer = comp.scenes[0].layers[0];
  layer.overlay_role = "mask";
  layer.clip_rect = { x: 0.1, y: 0.2, width: 0.5, height: 0.6 };
  assert.deepEqual(
    inverseTimelineCommands(
      [
        {
          command: "set_layer_clip_rect",
          scene_id: "scene-1",
          layer_id: "layer-1",
          clip_rect: { x: 0.2, y: 0.2, width: 0.4, height: 0.4 },
        },
      ],
      comp,
    ),
    [
      {
        command: "set_layer_clip_rect",
        scene_id: "scene-1",
        layer_id: "layer-1",
        clip_rect: { x: 0.1, y: 0.2, width: 0.5, height: 0.6 },
      },
    ],
  );
  assert.deepEqual(
    inverseTimelineCommands(
      [
        {
          command: "set_layer_overlay_role",
          scene_id: "scene-1",
          layer_id: "layer-1",
          overlay_role: "highlight",
        },
      ],
      comp,
    ),
    [
      {
        command: "set_layer_overlay_role",
        scene_id: "scene-1",
        layer_id: "layer-1",
        overlay_role: "mask",
      },
    ],
  );
  layer.clip_rect = null;
  layer.overlay_role = null;
  assert.equal(
    inverseTimelineCommands(
      [
        {
          command: "set_layer_clip_rect",
          scene_id: "scene-1",
          layer_id: "layer-1",
          clip_rect: { x: 0, y: 0, width: 1, height: 1 },
        },
      ],
      comp,
    )[0].clip_rect,
    null,
  );
  assert.equal(
    inverseTimelineCommands(
      [
        {
          command: "set_layer_overlay_role",
          scene_id: "scene-1",
          layer_id: "layer-1",
          overlay_role: "text",
        },
      ],
      comp,
    )[0].overlay_role,
    null,
  );
  assert.deepEqual(
    inverseTimelineCommands(
      [
        {
          command: "add_overlay",
          scene_id: "scene-1",
          overlay: { id: "overlay-1" },
        },
      ],
      comp,
    ),
    [{ command: "remove_layer", scene_id: "scene-1", layer_id: "overlay-1" }],
  );
  assert.equal(
    inverseTimelineCommands(
      [
        {
          command: "add_overlay",
          scene_id: "scene-1",
          overlay: {},
        },
      ],
      comp,
    ),
    null,
  );
});

test("inverseTimelineCommands removes an added overlay rect", () => {
  const comp = richComposition();
  assert.deepEqual(
    inverseTimelineCommands(
      [
        {
          command: "add_overlay_rect",
          scene_id: "scene-1",
          layer_id: "overlay-rect-1",
        },
      ],
      comp,
    ),
    [
      {
        command: "remove_layer",
        scene_id: "scene-1",
        layer_id: "overlay-rect-1",
      },
    ],
  );
  assert.equal(
    inverseTimelineCommands(
      [
        {
          command: "add_overlay_rect",
          scene_id: "scene-1",
        },
      ],
      comp,
    ),
    null,
  );
  assert.deepEqual(
    inverseTimelineCommands(
      [
        {
          command: "add_overlay_magnify",
          scene_id: "scene-1",
          layer_id: "magnify-1",
        },
      ],
      comp,
    ),
    [{ command: "remove_layer", scene_id: "scene-1", layer_id: "magnify-1" }],
  );
  assert.equal(
    inverseTimelineCommands(
      [
        {
          command: "add_overlay_magnify",
          scene_id: "scene-1",
        },
      ],
      comp,
    ),
    null,
  );
});

test("inverseTimelineCommands restores or clears an overlay target", () => {
  const comp = richComposition();
  const layer = comp.scenes[0].layers[0];
  const target = {
    kind: "image",
    asset: { asset_id: "asset-1", content_hash: "hash-1" },
  };
  layer.overlay_target = target;
  assert.deepEqual(
    inverseTimelineCommands(
      [
        {
          command: "set_overlay_target",
          scene_id: "scene-1",
          layer_id: "layer-1",
          target: null,
        },
      ],
      comp,
    ),
    [
      {
        command: "set_overlay_target",
        scene_id: "scene-1",
        layer_id: "layer-1",
        target,
      },
    ],
  );
  layer.overlay_target = null;
  assert.equal(
    inverseTimelineCommands(
      [
        {
          command: "set_overlay_target",
          scene_id: "scene-1",
          layer_id: "layer-1",
          target,
        },
      ],
      comp,
    )[0].target,
    null,
  );
  assert.equal(
    inverseTimelineCommands(
      [
        {
          command: "set_overlay_target",
          scene_id: "scene-1",
          layer_id: "missing",
          target,
        },
      ],
      comp,
    ),
    null,
  );
});
