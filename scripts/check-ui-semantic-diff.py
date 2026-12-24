#!/usr/bin/env python3
"""Compare capture state contracts (not pixels) between baseline and current.

The pixel diff remains the visual review diagnostic. This gate is stable when
WebView compositor/anti-alias output is nondeterministic: it verifies the same
screenshots/states exist and that page/view/theme/project/revision/focus,
overlays, viewport/overflow and region geometry are identical.
"""
from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path


def load_manifest(directory: Path) -> dict:
    return json.loads((directory / "manifest.json").read_text(encoding="utf-8"))


def records(manifest: dict) -> list[dict]:
    for key in ("captures", "viewports"):
        value = manifest.get(key)
        if isinstance(value, list):
            return value
    return []


def record_key(record: dict) -> tuple:
    return (
        record.get("id"),
        record.get("stateId"),
        record.get("width"),
        record.get("height"),
    )


def diff_state(baseline, current, path=""):
    """Return human-readable leaf differences for nested JSON state."""
    if type(baseline) is not type(current):
        return [(path or "$", baseline, current)]
    if isinstance(baseline, dict):
        out = []
        for key in sorted(set(baseline) | set(current)):
            child = f"{path}.{key}" if path else key
            if key not in baseline:
                out.append((child, None, current[key]))
            elif key not in current:
                out.append((child, baseline[key], None))
            else:
                out.extend(diff_state(baseline[key], current[key], child))
        return out
    if isinstance(baseline, list):
        if baseline == current:
            return []
        return [(path, baseline, current)]
    if baseline != current:
        return [(path, baseline, current)]
    return []


def compare_set(name: str, baseline_dir: Path, current_dir: Path) -> dict:
    baseline = records(load_manifest(baseline_dir))
    current = records(load_manifest(current_dir))
    baseline_by_key = {record_key(item): item for item in baseline}
    current_by_key = {record_key(item): item for item in current}
    missed = sorted(set(baseline_by_key) - set(current_by_key), key=str)
    extra = sorted(set(current_by_key) - set(baseline_by_key), key=str)
    checked = len(set(baseline_by_key) & set(current_by_key))
    mismatches = []
    for key in sorted(set(baseline_by_key) & set(current_by_key), key=str):
        b = baseline_by_key[key].get("state") or {}
        c = current_by_key[key].get("state") or {}
        diffs = diff_state(b, c)
        if diffs:
            mismatches.append({
                "key": list(key),
                "screenshot": baseline_by_key[key].get("screenshot"),
                "differences": [{"path": p, "baseline": b, "current": c} for p, b, c in diffs],
            })
    return {
        "name": name,
        "baseline": str(baseline_dir),
        "current": str(current_dir),
        "baselineRecords": len(baseline),
        "currentRecords": len(current),
        "checked": checked,
        "missing": [list(k) for k in missed],
        "extra": [list(k) for k in extra],
        "stateMismatches": mismatches,
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", required=True)
    parser.add_argument("--set", nargs=3, action="append", required=True, metavar=("NAME", "BASELINE", "CURRENT"))
    args = parser.parse_args()
    sets = [compare_set(name, Path(baseline), Path(current)) for name, baseline, current in args.set]
    totals = {
        "sets": len(sets),
        "screenshots": sum(s["checked"] for s in sets),
        "missing": sum(len(s["missing"]) for s in sets),
        "extra": sum(len(s["extra"]) for s in sets),
        "stateMismatches": sum(len(s["stateMismatches"]) for s in sets),
    }
    passed = totals["missing"] == 0 and totals["extra"] == 0 and totals["stateMismatches"] == 0
    report = {
        "schema": "autov.ui.semantic-diff.v1",
        "method": "manifest state contracts (not pixels); page/view/theme/project/revision/focus/overlays/viewport/overflow/regions",
        "passed": passed,
        "totals": totals,
        "sets": sets,
    }
    out = Path(args.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"UI_SEMANTIC passed={passed} sets={totals['sets']} screenshots={totals['screenshots']} "
          f"missing={totals['missing']} extra={totals['extra']} stateMismatches={totals['stateMismatches']}")
    for item in sets:
        if item["missing"] or item["extra"] or item["stateMismatches"]:
            print(f"- {item['name']}: missing={len(item['missing'])} extra={len(item['extra'])} "
                  f"stateMismatches={len(item['stateMismatches'])}")
            for mismatch in item["stateMismatches"][:5]:
                print(f"  {mismatch['key']} {mismatch['screenshot']}: "
                      f"{[d['path'] for d in mismatch['differences'][:8]]}")
    return 0 if passed else 1


if __name__ == "__main__":
    sys.exit(main())
