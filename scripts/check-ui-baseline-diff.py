#!/usr/bin/env python3
"""Compare committed UI screenshot baselines with a fresh capture.

The gate deliberately separates antialiasing noise from meaningful visual
change:

* a pixel is significant only when any RGB channel differs by more than
  --noise-channel (default 4);
* a screenshot fails when it has more than --max-significant-pixels
  (default 24) significant pixels.

A state mismatch, missing screenshot, unexpected screenshot or dimension
change is also a failure. Per-screenshot allowlist entries must carry a
reason and are recorded in the report instead of being silently ignored.
"""
from __future__ import annotations

import argparse
import fnmatch
import hashlib
import json
from datetime import datetime, timezone
from pathlib import Path
import sys

import numpy as np
from PIL import Image


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--set",
        action="append",
        nargs=3,
        metavar=("NAME", "BASELINE_DIR", "CURRENT_DIR"),
        required=True,
        help="One pixel-diff set; repeat for workbench, matrix, variants, etc.",
    )
    parser.add_argument("--out", default="target/ui32-visual-diff")
    parser.add_argument(
        "--noise-channel",
        type=int,
        default=4,
        help="Ignore per-channel deltas up to this value (default: 4).",
    )
    parser.add_argument(
        "--max-significant-pixels",
        type=int,
        default=24,
        help="Fail when pixels with a channel delta above --noise-channel exceed this count (default: 24).",
    )
    parser.add_argument(
        "--allowlist",
        default="scripts/ui-visual-diff-allowlist.json",
        help="Optional JSON allowlist (entries need screenshot + reason).",
    )
    return parser.parse_args()


def manifest_entries(directory: Path):
    manifest_path = directory / "manifest.json"
    if not manifest_path.exists():
        raise FileNotFoundError(f"missing manifest: {manifest_path}")
    data = json.loads(manifest_path.read_text(encoding="utf-8"))
    entries = data.get("captures")
    if entries is None:
        entries = data.get("viewports")
    if not isinstance(entries, list):
        raise ValueError(f"{manifest_path} has no captures/viewports list")
    return data, {entry["screenshot"]: entry for entry in entries}


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def json_key(value) -> str:
    return json.dumps(value, sort_keys=True, ensure_ascii=False, separators=(",", ":"))


def read_allowlist(path: Path, explicit: bool):
    if not path.exists():
        if explicit:
            raise FileNotFoundError(f"missing allowlist: {path}")
        return []
    data = json.loads(path.read_text(encoding="utf-8"))
    entries = data.get("entries") if isinstance(data, dict) else data
    if not isinstance(entries, list):
        raise ValueError(f"{path}: allowlist must be a list or {{entries:[...]}}")
    valid = []
    for index, entry in enumerate(entries):
        if not isinstance(entry, dict) or not entry.get("screenshot") or not str(entry.get("reason", "")).strip():
            raise ValueError(f"{path}: entry {index} needs screenshot and reason")
        valid.append(entry)
    return valid


def allowlisted(entries, screenshot: str):
    for entry in entries:
        if fnmatch.fnmatch(screenshot, entry["screenshot"]):
            return entry
    return None


def compare_pair(baseline_dir: Path, current_dir: Path, noise_channel: int, max_pixels: int, allowlist):
    baseline_manifest, baseline_entries = manifest_entries(baseline_dir)
    current_manifest, current_entries = manifest_entries(current_dir)
    missing = sorted(set(baseline_entries) - set(current_entries))
    extra = sorted(set(current_entries) - set(baseline_entries))
    state_mismatches = []
    same_sha = 0
    minor_noise = []
    allowlisted_rows = []
    regressions = []

    for name in sorted(set(baseline_entries) & set(current_entries)):
        base_entry = baseline_entries[name]
        cur_entry = current_entries[name]
        if json_key(base_entry.get("state")) != json_key(cur_entry.get("state")):
            state_mismatches.append({
                "screenshot": name,
                "id": base_entry.get("id"),
                "stateId": base_entry.get("stateId"),
            })

        base_path = baseline_dir / name
        cur_path = current_dir / name
        if not base_path.exists() or not cur_path.exists():
            regressions.append({"screenshot": name, "kind": "missing_file"})
            continue

        base_sha = sha256_file(base_path)
        cur_sha = sha256_file(cur_path)
        if base_sha == cur_sha:
            same_sha += 1
            continue

        base_image = Image.open(base_path).convert("RGB")
        cur_image = Image.open(cur_path).convert("RGB")
        if base_image.size != cur_image.size:
            regressions.append({
                "screenshot": name, "kind": "dimension_change",
                "baselineDimensions": list(base_image.size),
                "currentDimensions": list(cur_image.size),
            })
            continue
        base_array = np.asarray(base_image, dtype=np.int16)
        cur_array = np.asarray(cur_image, dtype=np.int16)
        delta = np.abs(base_array - cur_array).max(axis=2)
        changed = int(np.count_nonzero(delta))
        significant_mask = delta > noise_channel
        significant = int(np.count_nonzero(significant_mask))
        row = {
            "screenshot": name,
            "id": base_entry.get("id"),
            "stateId": base_entry.get("stateId"),
            "changedPixels": changed,
            "significantPixels": significant,
            "totalPixels": int(delta.size),
            "significantRatio": significant / max(1, delta.size),
            "maxChannelDelta": int(delta.max()),
            "bbox": None if not significant else [
                int(np.where(significant_mask)[1].min()),
                int(np.where(significant_mask)[0].min()),
                int(np.where(significant_mask)[1].max()) + 1,
                int(np.where(significant_mask)[0].max()) + 1,
            ],
        }
        entry = allowlisted(allowlist, name)
        if significant > max_pixels:
            if entry:
                row["allowReason"] = entry["reason"]
                allowlisted_rows.append(row)
            else:
                regressions.append({**row, "kind": "pixel_delta"})
        else:
            minor_noise.append(row)

    result = {
        "baseline": str(baseline_dir),
        "current": str(current_dir),
        "baselineSourceCommit": baseline_manifest.get("sourceCommit"),
        "currentSourceCommit": current_manifest.get("sourceCommit"),
        "total": len(set(baseline_entries) | set(current_entries)),
        "sameSha": same_sha,
        "minorNoise": len(minor_noise),
        "allowlisted": len(allowlisted_rows),
        "missing": missing,
        "extra": extra,
        "stateMismatches": state_mismatches,
        "regressions": regressions,
        "minorNoiseDetails": minor_noise,
        "allowlistedDetails": allowlisted_rows,
    }
    return result


def main() -> int:
    args = parse_args()
    out_dir = Path(args.out)
    out_dir.mkdir(parents=True, exist_ok=True)
    allowlist_path = Path(args.allowlist)
    explicit_allowlist = "--allowlist" in sys.argv
    allowlist = read_allowlist(allowlist_path, explicit_allowlist)

    sets = []
    for name, baseline, current in args.set:
        row = compare_pair(
            Path(baseline).resolve(), Path(current).resolve(),
            args.noise_channel, args.max_significant_pixels, allowlist
        )
        sets.append({"name": name, **row})

    total_regressions = sum(len(s["regressions"]) for s in sets)
    total_missing = sum(len(s["missing"]) for s in sets)
    total_extra = sum(len(s["extra"]) for s in sets)
    total_state_mismatches = sum(len(s["stateMismatches"]) for s in sets)
    passed = not (total_regressions or total_missing or total_extra or total_state_mismatches)
    report = {
        "checkedAt": datetime.now(timezone.utc).isoformat(),
        "thresholds": {
            "noiseChannel": args.noise_channel,
            "maxSignificantPixels": args.max_significant_pixels,
        },
        "allowlistPath": str(allowlist_path.resolve()) if allowlist_path.exists() else None,
        "allowlistEntries": len(allowlist),
        "passed": passed,
        "totals": {
            "sets": len(sets),
            "screenshots": sum(s["total"] for s in sets),
            "sameSha": sum(s["sameSha"] for s in sets),
            "minorNoise": sum(s["minorNoise"] for s in sets),
            "allowlisted": sum(s["allowlisted"] for s in sets),
            "regressions": total_regressions,
            "missing": total_missing,
            "extra": total_extra,
            "stateMismatches": total_state_mismatches,
        },
        "sets": sets,
    }
    (out_dir / "summary.json").write_text(json.dumps(report, indent=2, ensure_ascii=False), encoding="utf-8")

    lines = [
        "# UI visual diff gate",
        "",
        f"- passed: **{passed}**",
        f"- thresholds: noiseChannel={args.noise_channel}, maxSignificantPixels={args.max_significant_pixels}",
        f"- screenshots: {report['totals']['screenshots']} / sameSha: {report['totals']['sameSha']} / minorNoise: {report['totals']['minorNoise']} / allowlisted: {report['totals']['allowlisted']}",
        f"- regressions: {total_regressions} / missing: {total_missing} / extra: {total_extra} / stateMismatches: {total_state_mismatches}",
        "",
    ]
    for item in sets:
        lines.append(f"## {item['name']} — total {item['total']}, same {item['sameSha']}, noise {item['minorNoise']}, regressions {len(item['regressions'])}")
        for failure in item["regressions"]:
            lines.append(f"- {failure['screenshot']}: {failure.get('kind')} sig={failure.get('significantPixels')} max={failure.get('maxChannelDelta')} bbox={failure.get('bbox')}")
        for state in item["stateMismatches"]:
            lines.append(f"- STATE {state['screenshot']} {state['id']}/{state['stateId']}")
        if item["missing"]:
            lines.append(f"- missing: {', '.join(item['missing'])}")
        if item["extra"]:
            lines.append(f"- extra: {', '.join(item['extra'])}")
        lines.append("")
    (out_dir / "summary.md").write_text("\n".join(lines), encoding="utf-8")

    print(f"UI_DIFF passed={passed} screenshots={report['totals']['screenshots']} regressions={total_regressions} missing={total_missing} extra={total_extra} stateMismatches={total_state_mismatches}");
    print(f"UI_DIFF_SUMMARY {out_dir / 'summary.json'}")
    return 0 if passed else 1


if __name__ == "__main__":
    raise SystemExit(main())
