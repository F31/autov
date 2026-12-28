/**
 * Small, explicit inverse-command table for the timeline commands the
 * workbench already previews. History entries stay client-side hints: every
 * replay still goes through Host preview_change and adopt_proposal, producing a
 * new Revision instead of rewriting existing history.
 */
const clone = (value) => JSON.parse(JSON.stringify(value ?? null));

function findTrack(composition, trackId) {
  return (
    (composition?.tracks ?? []).find((track) => track.id === trackId) ?? null
  );
}

function findItem(composition, trackId, itemId) {
  return (
    findTrack(composition, trackId)?.items?.find(
      (item) => item.id === itemId,
    ) ?? null
  );
}

function findScene(composition, sceneId) {
  return (
    (composition?.scenes ?? []).find((scene) => scene.id === sceneId) ?? null
  );
}

function findLayer(composition, sceneId, layerId) {
  return (
    findScene(composition, sceneId)?.layers?.find(
      (layer) => layer.id === layerId,
    ) ?? null
  );
}

function findComponent(composition, instanceId) {
  return (
    (composition?.components ?? []).find(
      (instance) => instance.instance_id === instanceId,
    ) ?? null
  );
}

function componentOverrideValue(manual, property) {
  if (!manual || typeof property !== "string") return null;
  if (property === "transform" && manual.transform)
    return { kind: "transform", transform: clone(manual.transform) };
  if (property === "opacity" && manual.opacity !== undefined)
    return { kind: "opacity", opacity: manual.opacity };
  if (property === "text" && manual.text !== undefined)
    return { kind: "text", text: manual.text };
  if (property === "color" && manual.color)
    return { kind: "color", color: clone(manual.color) };
  if (property === "width" && manual.width !== undefined)
    return { kind: "width", width: manual.width };
  if (property === "height" && manual.height !== undefined)
    return { kind: "height", height: manual.height };
  if (property === "corner_radius" && manual.corner_radius !== undefined) {
    return { kind: "corner_radius", corner_radius: manual.corner_radius };
  }
  if (property === "asset" && manual.asset)
    return { kind: "asset", asset: clone(manual.asset) };
  return null;
}

export function inverseTimelineCommands(commands, composition) {
  if (!Array.isArray(commands) || commands.length === 0 || !composition)
    return null;
  if (
    commands.length === 2 &&
    commands[0].command === "add_scene" &&
    commands[1].command === "set_primary_placement"
  ) {
    const added = commands[0];
    const previousPlacement = composition.primary_scene_track?.placement;
    const nextPlacement = commands[1].placement;
    if (!previousPlacement || !nextPlacement) return null;
    if (
      previousPlacement.mode !== "sequential" ||
      nextPlacement.mode !== "sequential"
    )
      return null;
    const expectedOrder = [
      ...(previousPlacement.ordered_refs ?? []),
      added.scene_id,
    ];
    if (
      JSON.stringify(nextPlacement.ordered_refs ?? []) !==
      JSON.stringify(expectedOrder)
    )
      return null;
    if (
      JSON.stringify(nextPlacement.constraints ?? []) !==
      JSON.stringify(previousPlacement.constraints ?? [])
    )
      return null;
    return [{ command: "remove_scene", scene_id: added.scene_id }];
  }
  if (commands.length !== 1) return null;
  const [command] = commands;
  if (!command || typeof command.command !== "string") return null;
  switch (command.command) {
    case "set_track_item_timing": {
      const item = findItem(composition, command.track_id, command.item_id);
      if (!item) return null;
      return [
        {
          command: "set_track_item_timing",
          track_id: command.track_id,
          item_id: command.item_id,
          start: clone(item.start),
          duration: clone(item.duration),
        },
      ];
    }
    case "set_track_item_source_range": {
      const item = findItem(composition, command.track_id, command.item_id);
      if (!item) return null;
      return [
        {
          command: "set_track_item_source_range",
          track_id: command.track_id,
          item_id: command.item_id,
          source_range: item.source_range ? clone(item.source_range) : null,
        },
      ];
    }
    case "set_track_flags": {
      const track = findTrack(composition, command.track_id);
      if (!track) return null;
      return [
        {
          command: "set_track_flags",
          track_id: command.track_id,
          muted: track.muted === true,
          locked: track.locked === true,
        },
      ];
    }
    case "add_track":
      return command.track?.id
        ? [{ command: "remove_track", track_id: command.track.id }]
        : null;
    case "remove_track": {
      const track = findTrack(composition, command.track_id);
      if (!track) return null;
      return [{ command: "add_track", track: clone(track) }];
    }
    case "add_track_item":
      return command.item?.id
        ? [
            {
              command: "remove_track_item",
              track_id: command.track_id,
              item_id: command.item.id,
            },
          ]
        : null;
    case "remove_track_item": {
      const item = findItem(composition, command.track_id, command.item_id);
      if (!item) return null;
      return [
        {
          command: "add_track_item",
          track_id: command.track_id,
          item: clone(item),
        },
      ];
    }
    case "set_layer_text": {
      const layer = findLayer(composition, command.scene_id, command.layer_id);
      if (!layer || layer.content?.kind !== "text") return null;
      return [
        {
          command: "set_layer_text",
          scene_id: command.scene_id,
          layer_id: command.layer_id,
          text: layer.content.text,
        },
      ];
    }
    case "set_scene_duration": {
      const scene = findScene(composition, command.scene_id);
      if (
        !scene ||
        scene.duration?.kind !== "fixed" ||
        !scene.duration.duration
      )
        return null;
      return [
        {
          command: "set_scene_duration",
          scene_id: command.scene_id,
          duration: clone(scene.duration.duration),
        },
      ];
    }
    case "add_layer":
      return command.layer?.id
        ? [
            {
              command: "remove_layer",
              scene_id: command.scene_id,
              layer_id: command.layer.id,
            },
          ]
        : null;
    case "remove_layer": {
      const layer = findLayer(composition, command.scene_id, command.layer_id);
      if (!layer) return null;
      return [
        {
          command: "add_layer",
          scene_id: command.scene_id,
          layer: clone(layer),
        },
      ];
    }
    case "set_layer_opacity": {
      const layer = findLayer(composition, command.scene_id, command.layer_id);
      if (!layer) return null;
      return [
        {
          command: "set_layer_opacity",
          scene_id: command.scene_id,
          layer_id: command.layer_id,
          opacity: layer.opacity,
        },
      ];
    }
    case "set_layer_transform": {
      const layer = findLayer(composition, command.scene_id, command.layer_id);
      if (!layer) return null;
      return [
        {
          command: "set_layer_transform",
          scene_id: command.scene_id,
          layer_id: command.layer_id,
          transform: clone(layer.transform),
        },
      ];
    }
    case "set_layer_clip_rect": {
      const layer = findLayer(composition, command.scene_id, command.layer_id);
      if (!layer) return null;
      return [
        {
          command: "set_layer_clip_rect",
          scene_id: command.scene_id,
          layer_id: command.layer_id,
          clip_rect: layer.clip_rect ? clone(layer.clip_rect) : null,
        },
      ];
    }
    case "set_layer_overlay_role": {
      const layer = findLayer(composition, command.scene_id, command.layer_id);
      if (!layer) return null;
      return [
        {
          command: "set_layer_overlay_role",
          scene_id: command.scene_id,
          layer_id: command.layer_id,
          overlay_role: layer.overlay_role ?? null,
        },
      ];
    }
    case "add_overlay":
      return command.overlay?.id
        ? [
            {
              command: "remove_layer",
              scene_id: command.scene_id,
              layer_id: command.overlay.id,
            },
          ]
        : null;
    case "add_overlay_rect":
      return command.layer_id
        ? [
            {
              command: "remove_layer",
              scene_id: command.scene_id,
              layer_id: command.layer_id,
            },
          ]
        : null;
    case "add_overlay_magnify":
      return command.layer_id
        ? [
            {
              command: "remove_layer",
              scene_id: command.scene_id,
              layer_id: command.layer_id,
            },
          ]
        : null;
    case "set_overlay_target": {
      const layer = findLayer(composition, command.scene_id, command.layer_id);
      if (!layer) return null;
      return [
        {
          command: "set_overlay_target",
          scene_id: command.scene_id,
          layer_id: command.layer_id,
          target: layer.overlay_target ? clone(layer.overlay_target) : null,
        },
      ];
    }
    case "set_layer_asset": {
      const layer = findLayer(composition, command.scene_id, command.layer_id);
      if (!layer || layer.content?.kind !== "image" || !layer.content.asset)
        return null;
      return [
        {
          command: "set_layer_asset",
          scene_id: command.scene_id,
          layer_id: command.layer_id,
          asset: clone(layer.content.asset),
        },
      ];
    }
    case "set_canvas": {
      const canvas = composition.canvas;
      if (!canvas) return null;
      return [
        {
          command: "set_canvas",
          width: canvas.width,
          height: canvas.height,
          background: clone(canvas.background),
        },
      ];
    }
    case "add_manual_lock":
      return command.lock
        ? [{ command: "remove_manual_lock", lock: clone(command.lock) }]
        : null;
    case "remove_manual_lock": {
      const lock = (composition.manual_locks ?? []).find(
        (entry) => JSON.stringify(entry) === JSON.stringify(command.lock),
      );
      if (!lock) return null;
      return [{ command: "add_manual_lock", lock: clone(lock) }];
    }
    case "set_component_slot": {
      const instance = findComponent(composition, command.instance_id);
      const previous = instance?.slot_values?.[command.slot_name];
      if (!previous) return null;
      return [
        {
          command: "set_component_slot",
          instance_id: command.instance_id,
          slot_name: command.slot_name,
          value: clone(previous),
        },
      ];
    }
    case "instantiate_component":
      return command.instance?.instance_id
        ? [
            {
              command: "remove_component_instance",
              instance_id: command.instance.instance_id,
            },
          ]
        : null;
    case "set_component_data_ref": {
      const instance = findComponent(composition, command.instance_id);
      if (!instance) return null;
      return [
        {
          command: "set_component_data_ref",
          instance_id: command.instance_id,
          data_ref: instance.data_ref ? clone(instance.data_ref) : null,
        },
      ];
    }
    case "set_component_override": {
      const instance = findComponent(composition, command.instance_id);
      if (!instance) return null;
      const manual = instance.manual_override?.[command.subobject_id];
      const previous = componentOverrideValue(manual, command.property);
      if (previous) {
        return [
          {
            command: "set_component_override",
            instance_id: command.instance_id,
            subobject_id: command.subobject_id,
            property: command.property,
            value: previous,
          },
        ];
      }
      return [
        {
          command: "clear_component_override",
          instance_id: command.instance_id,
          subobject_id: command.subobject_id,
          property: command.property,
        },
      ];
    }
    case "clear_component_override": {
      const instance = findComponent(composition, command.instance_id);
      if (!instance) return null;
      const manual = instance.manual_override?.[command.subobject_id];
      const previous = componentOverrideValue(manual, command.property);
      if (!previous) return null;
      return [
        {
          command: "set_component_override",
          instance_id: command.instance_id,
          subobject_id: command.subobject_id,
          property: command.property,
          value: previous,
        },
      ];
    }
    case "set_component_style_override": {
      const instance = findComponent(composition, command.instance_id);
      if (!instance) return null;
      return instance.style_override
        ? [
            {
              command: "set_component_style_override",
              instance_id: command.instance_id,
              style_id: instance.style_override,
            },
          ]
        : [
            {
              command: "clear_component_style_override",
              instance_id: command.instance_id,
            },
          ];
    }
    case "clear_component_style_override": {
      const instance = findComponent(composition, command.instance_id);
      if (!instance) return null;
      return instance.style_override
        ? [
            {
              command: "set_component_style_override",
              instance_id: command.instance_id,
              style_id: instance.style_override,
            },
          ]
        : null;
    }
    case "set_component_animation_intent": {
      const instance = findComponent(composition, command.instance_id);
      if (!instance) return null;
      return instance.animation_intent
        ? [
            {
              command: "set_component_animation_intent",
              instance_id: command.instance_id,
              intent_id: instance.animation_intent,
            },
          ]
        : [
            {
              command: "clear_component_animation_intent",
              instance_id: command.instance_id,
            },
          ];
    }
    case "clear_component_animation_intent": {
      const instance = findComponent(composition, command.instance_id);
      if (!instance) return null;
      return instance.animation_intent
        ? [
            {
              command: "set_component_animation_intent",
              instance_id: command.instance_id,
              intent_id: instance.animation_intent,
            },
          ]
        : null;
    }
    case "add_animation":
      return command.animation?.id
        ? [
            {
              command: "remove_animation",
              scene_id: command.scene_id,
              animation_id: command.animation.id,
            },
          ]
        : null;
    case "remove_animation": {
      const animation = findScene(
        composition,
        command.scene_id,
      )?.animations?.find((entry) => entry.id === command.animation_id);
      if (!animation) return null;
      return [
        {
          command: "add_animation",
          scene_id: command.scene_id,
          animation: clone(animation),
        },
      ];
    }
    case "set_primary_placement":
      return composition.primary_scene_track?.placement
        ? [
            {
              command: "set_primary_placement",
              placement: clone(composition.primary_scene_track.placement),
            },
          ]
        : null;
    case "add_scene":
      return command.scene_id
        ? [{ command: "remove_scene", scene_id: command.scene_id }]
        : null;
    case "remove_scene": {
      const scene = findScene(composition, command.scene_id);
      if (
        !scene ||
        scene.duration?.kind !== "fixed" ||
        !scene.duration.duration
      )
        return null;
      const inverse = [
        {
          command: "add_scene",
          scene_id: command.scene_id,
          duration: clone(scene.duration.duration),
        },
      ];
      for (const layer of scene.layers ?? []) {
        inverse.push({
          command: "add_layer",
          scene_id: command.scene_id,
          layer: clone(layer),
        });
      }
      for (const animation of scene.animations ?? []) {
        inverse.push({
          command: "add_animation",
          scene_id: command.scene_id,
          animation: clone(animation),
        });
      }
      const placement = composition.primary_scene_track?.placement;
      if (placement)
        inverse.push({
          command: "set_primary_placement",
          placement: clone(placement),
        });
      return inverse;
    }
    default:
      return null;
  }
}
