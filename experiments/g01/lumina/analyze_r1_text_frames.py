#!/usr/bin/env python3
"""Checks for the G01 Lumina R1 text probe (native vs. adapter evidence).

Reads PNGs/logs produced by lumina-cli 0.5.0 under renders/r1text/ and prints a
deterministic pass/fail report. Every number comes from files on disk.
"""

from __future__ import annotations

import hashlib
from pathlib import Path

import numpy as np
from PIL import Image

BASE = Path(__file__).resolve().parent
R1 = BASE / "renders" / "r1text"
SKIA = R1 / "skia"
NATIVE = SKIA / "native"
FRAMES_A = NATIVE / "seq_a"
FRAMES_B = NATIVE / "seq_b"
PREVIEWS = NATIVE / "previews"
LOGS = R1 / "logs"
CONTROL_PREVIEW = SKIA / "control" / "preview_t0.0.png"
NOTO_ONLY_PREVIEW = SKIA / "noto_only" / "preview_t0.0.png"
ADAPTER_PREVIEW = SKIA / "adapter" / "preview_t0.0.png"
MISSING_PREVIEW = SKIA / "missing_glyph" / "preview_t0.0.png"

WIDTH, HEIGHT = 1920, 1080
FRAME_COUNT = 300
BACKGROUND = (0x10, 0x20, 0x30)
MOVER_RED = (0xE0, 0x40, 0x40)
OVERLAY_BLEND = (0x10 // 2, 0x20 // 2, 0x30 // 2)
SEEKS = [
    (0.0, 0, "preview_t0.0.png"),
    (5.0, 150, "preview_t5.0.png"),
    (9.9666667, 299, "preview_t9.9666667.png"),
]


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def load_rgba(path: Path) -> np.ndarray:
    with Image.open(path) as image:
        return np.asarray(image.convert("RGBA"))


def rgb_at(image: np.ndarray, x: int, y: int) -> tuple[int, int, int]:
    pixel = image[y, x]
    return (int(pixel[0]), int(pixel[1]), int(pixel[2]))


def check(name: str, passed: bool, detail: str) -> bool:
    print(f"[{'PASS' if passed else 'FAIL'}] {name}: {detail}")
    return passed


def white_stats(image: np.ndarray, x0: int, y0: int, x1: int, y1: int) -> tuple[int, object]:
    region = image[y0:y1, x0:x1]
    whiteish = np.all(region[:, :, :3] > 200, axis=2)
    ys, xs = np.nonzero(whiteish)
    if len(xs) == 0:
        return 0, None
    return int(len(xs)), [
        int(xs.min()) + x0,
        int(ys.min()) + y0,
        int(xs.max()) + x0,
        int(ys.max()) + y0,
    ]


def validation_is_clean(path: Path) -> bool:
    text = read_text_auto(path)
    return (
        '"valid": true' in text
        and '"errors": []' in text
        and '"warnings": []' in text
        and "exit=0" in text
    )


def read_text_auto(path: Path) -> str:
    """PowerShell Tee-Object may write UTF-16LE with BOM on this host."""
    data = path.read_bytes()
    if data.startswith(b"\xff\xfe") or data.startswith(b"\xfe\xff"):
        return data.decode("utf-16")
    return data.decode("utf-8-sig", errors="replace")


def main() -> int:
    results: list[bool] = []

    frames = sorted(FRAMES_A.glob("frame_*.png"))
    names = [f.name for f in frames]
    expected_names = [f"frame_{i:04d}.png" for i in range(FRAME_COUNT)]
    results.append(
        check("frame_count", len(frames) == FRAME_COUNT, f"{len(frames)} frames in {FRAMES_A}")
    )
    results.append(
        check(
            "frame_names",
            names == expected_names,
            f"first={names[0] if names else None} last={names[-1] if names else None}",
        )
    )

    dimensions = set()
    modes = set()
    min_alpha = 255
    for frame in frames:
        with Image.open(frame) as image:
            dimensions.add(image.size)
            modes.add(image.mode)
        min_alpha = min(min_alpha, int(load_rgba(frame)[:, :, 3].min()))
    results.append(
        check("dimensions", dimensions == {(WIDTH, HEIGHT)}, f"{sorted(dimensions)}")
    )
    results.append(
        check(
            "png_mode_and_opaque_alpha",
            modes == {"RGBA"} and min_alpha == 255,
            f"mode={sorted(modes)} min_alpha={min_alpha}",
        )
    )

    frame0 = load_rgba(FRAMES_A / "frame_0000.png")
    frame150 = load_rgba(FRAMES_A / "frame_0150.png")
    frame299 = load_rgba(FRAMES_A / "frame_0299.png")

    bg = rgb_at(frame0, 10, 10)
    results.append(
        check("background", bg == BACKGROUND, f"pixel(10,10)={bg} expected={BACKGROUND}")
    )

    overlay = {
        (1450, 580): rgb_at(frame0, 1450, 580),
        (1600, 720): rgb_at(frame0, 1600, 720),
        (1780, 870): rgb_at(frame0, 1780, 870),
    }
    results.append(
        check(
            "alpha_overlay_50pct_black",
            all(rgb == OVERLAY_BLEND for rgb in overlay.values()),
            f"samples={overlay} expected={OVERLAY_BLEND}",
        )
    )
    around = {
        (1400, 720): rgb_at(frame0, 1400, 720),
        (1600, 550): rgb_at(frame0, 1600, 550),
        (1810, 720): rgb_at(frame0, 1810, 720),
    }
    results.append(
        check(
            "outside_overlay_is_background",
            all(rgb == BACKGROUND for rgb in around.values()),
            f"samples={around}",
        )
    )

    mover = {
        "frame0@(200,820)": (rgb_at(frame0, 200, 820), MOVER_RED),
        "frame150@(900,820)": (rgb_at(frame150, 900, 820), MOVER_RED),
        "frame299@(1600,905)": (rgb_at(frame299, 1600, 905), MOVER_RED),
        "frame299@(200,820)": (rgb_at(frame299, 200, 820), BACKGROUND),
    }
    results.append(
        check(
            "mover_samples",
            all(actual == expected for actual, expected in mover.values()),
            f"{ {k: v[0] for k, v in mover.items()} }",
        )
    )

    # Native text behavior: no wrapping, single line clipped at the canvas edge.
    title_pixels, title_bbox = white_stats(frame0, 100, 140, 1920, 300)
    between_pixels, _ = white_stats(frame0, 100, 300, 1920, 560)
    results.append(
        check(
            "native_wrap_line_is_single_clipped_line",
            title_pixels > 5000
            and title_bbox is not None
            and int(title_bbox[2]) >= 1900
            and between_pixels == 0,
            f"title_white={title_pixels} bbox={title_bbox} "
            f"white_pixels_between_y300_y560={between_pixels} "
            "(probe measured single-line advance width 3354.84px > 1300 max_width and > 1800px available)",
        )
    )

    emoji_pixels, emoji_bbox = white_stats(frame0, 100, 600, 1400, 760)
    results.append(
        check(
            "native_emoji_line_present",
            emoji_pixels > 1000,
            f"white_pixels={emoji_pixels} bbox={emoji_bbox} "
            "(rendered as Noto .notdef tofu boxes, visual inspection)",
        )
    )

    native_hash = sha256(PREVIEWS / "preview_t0.0.png")
    control_hash = sha256(CONTROL_PREVIEW)
    noto_only_hash = sha256(NOTO_ONLY_PREVIEW)
    results.append(
        check(
            "max_width_ignored",
            native_hash == control_hash,
            f"native_sha={native_hash} control_sha={control_hash} "
            "(scene with and without max_width:1300 identical; validate reported no UNKNOWN_PROPERTY)",
        )
    )
    results.append(
        check(
            "configured_fallback_fonts_have_no_effect",
            native_hash == noto_only_hash,
            f"native_sha={native_hash} noto_only_sha={noto_only_hash} "
            "(3-font stack vs Noto-only identical frame)",
        )
    )

    results.append(
        check(
            "validation_clean_including_ignored_max_width_and_missing_glyphs",
            all(
                validation_is_clean(LOGS / name)
                for name in [
                    "validate-g01-lumina-r1-native.json",
                    "validate-g01-lumina-r1-native-control.json",
                    "validate-g01-lumina-r1-noto-only.json",
                    "validate-g01-lumina-r1-emoji-direct.json",
                    "validate-adapter.json",
                    "validate-missing-glyph-lsf.json",
                ]
            ),
            "all validate JSON files: valid=true, errors=[], warnings=[], exit=0",
        )
    )

    frames_b = sorted(FRAMES_B.glob("frame_*.png"))
    mismatched = []
    if len(frames_b) == len(frames):
        for frame_a, frame_b in zip(frames, frames_b):
            if sha256(frame_a) != sha256(frame_b):
                mismatched.append(frame_a.name)
    results.append(
        check(
            "repeat_sequential_byte_identical",
            len(frames_b) == FRAME_COUNT and not mismatched,
            f"compared={min(len(frames), len(frames_b))} mismatched={mismatched[:5]}",
        )
    )

    for seconds, frame_index, preview_name in SEEKS:
        preview_path = PREVIEWS / preview_name
        sequential_path = FRAMES_A / f"frame_{frame_index:04d}.png"
        if not preview_path.exists():
            results.append(check(f"seek_{seconds}s", False, f"missing {preview_path}"))
            continue
        preview = load_rgba(preview_path)
        sequential = load_rgba(sequential_path)
        diff = np.abs(preview.astype(np.int16) - sequential.astype(np.int16))
        max_abs = int(diff.max())
        diff_pixels = int(np.count_nonzero(np.any(diff != 0, axis=2)))
        same_bytes = sha256(preview_path) == sha256(sequential_path)
        results.append(
            check(
                f"seek_{seconds}s_vs_frame_{frame_index:04d}",
                max_abs == 0 and same_bytes,
                f"sha_equal={same_bytes} max_abs_diff={max_abs} differing_pixels={diff_pixels}",
            )
        )

    # Adapter-assisted scene: pre-wrapped lines must each stay within
    # x=120..1420 (max_width 1300) and the overflow column must be empty.
    adapter = load_rgba(ADAPTER_PREVIEW)
    adapter_lines = {
        "line0": (150, 245),
        "line1": (245, 338),
        "line2": (338, 432),
    }
    line_details = {}
    lines_ok = True
    for name, (y0, y1) in adapter_lines.items():
        pixels, bbox = white_stats(adapter, 100, y0, 1600, y1)
        line_details[name] = {"white_pixels": pixels, "bbox": bbox}
        lines_ok = lines_ok and pixels > 1000 and bbox is not None and int(bbox[2]) <= 1420
    overflow_pixels, _ = white_stats(adapter, 1420, 140, 1920, 460)
    results.append(
        check(
            "adapter_wrapped_lines_within_max_width",
            lines_ok and overflow_pixels == 0,
            f"lines={line_details} white_pixels_x1420_to_1920_y140_to_460={overflow_pixels}",
        )
    )

    adapter_emoji_pixels, adapter_emoji_bbox = white_stats(adapter, 900, 600, 1000, 760)
    native_emoji_wide_pixels, _ = white_stats(frame0, 900, 600, 1000, 760)
    results.append(
        check(
            "adapter_explicit_emoji_routing_visible",
            adapter_emoji_pixels > 0 and native_emoji_wide_pixels == 0,
            f"adapter_x900_to_1000_white={adapter_emoji_pixels} bbox={adapter_emoji_bbox} "
            f"native_same_region_white={native_emoji_wide_pixels}",
        )
    )

    # Missing glyph: U+FDD0 has ink (tofu box) and still validates cleanly; the
    # preview log contains no warning/error.
    missing = load_rgba(MISSING_PREVIEW)
    missing_ink, missing_bbox = white_stats(missing, 185, 40, 240, 130)
    preview_log = read_text_auto(LOGS / "preview-missing-glyph-t0.0.log").lower()
    results.append(
        check(
            "missing_glyph_renders_tofu_and_is_not_reported",
            missing_ink > 0
            and "warn" not in preview_log
            and "error" not in preview_log,
            f"tofu_region_white_pixels={missing_ink} bbox={missing_bbox} "
            f"preview_log_has_warn_or_error={'warn' in preview_log or 'error' in preview_log}",
        )
    )

    passed = sum(1 for result in results if result)
    print(f"SUMMARY passed={passed} failed={len(results) - passed} total={len(results)}")
    return 0 if all(results) else 1


if __name__ == "__main__":
    raise SystemExit(main())
