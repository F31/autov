/**
 * Small, explicit inverse-command table for the timeline commands the
 * workbench already previews. History entries stay client-side hints: every
 * replay still goes through Host preview_change and adopt_proposal, producing a
 * new Revision instead of rewriting existing history.
 */
const clone = (value) => JSON.parse(JSON.stringify(value ?? null));

function findTrack(composition, trackId) {
  return (composition?.tracks ?? []).find((track) => track.id === trackId) ?? null;
}

function findItem(composition, trackId, itemId) {
  return findTrack(composition, trackId)?.items?.find((item) => item.id === itemId) ?? null;
}

export function inverseTimelineCommands(commands, composition) {
  if (!Array.isArray(commands) || commands.length !== 1 || !composition) return null;
  const [command] = commands;
  if (!command || typeof command.command !== "string") return null;
  switch (command.command) {
    case "set_track_item_timing": {
      const item = findItem(composition, command.track_id, command.item_id);
      if (!item) return null;
      return [{
        command: "set_track_item_timing",
        track_id: command.track_id,
        item_id: command.item_id,
        start: clone(item.start),
        duration: clone(item.duration)
      }];
    }
    case "set_track_item_source_range": {
      const item = findItem(composition, command.track_id, command.item_id);
      if (!item) return null;
      return [{
        command: "set_track_item_source_range",
        track_id: command.track_id,
        item_id: command.item_id,
        source_range: item.source_range ? clone(item.source_range) : null
      }];
    }
    case "set_track_flags": {
      const track = findTrack(composition, command.track_id);
      if (!track) return null;
      return [{
        command: "set_track_flags",
        track_id: command.track_id,
        muted: track.muted === true,
        locked: track.locked === true
      }];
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
        ? [{ command: "remove_track_item", track_id: command.track_id, item_id: command.item.id }]
        : null;
    case "remove_track_item": {
      const item = findItem(composition, command.track_id, command.item_id);
      if (!item) return null;
      return [{ command: "add_track_item", track_id: command.track_id, item: clone(item) }];
    }
    default:
      return null;
  }
}
