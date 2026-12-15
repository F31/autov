#!/usr/bin/env python3
"""Pixel checks for the G01 Lumina spike evidence.

Run with a Python that has Pillow + numpy:
    python analyze_frames.py

Reads the rendered evidence from ./renders/skia/ and prints a deterministic
report. No network access, no mock data: every number comes from the PNGs on
disk produced by lumina-cli 0.5.0.
"""

from __future__ import annotations

import hashlib
from pathlib import Path

import numpy as np
from PIL import Image, ImageFont

BASE = Path(__file__).resolve().parent
SKIA = BASE / "renders" / "skia"
FRAMES_A = SKIA / "seq_a"
FRAMES_B = SKIA / "seq_b"
PREVIEWS = SKIA / "previews"

WIDTH, HEIGHT = 640, 360
BACKGROUND = (0x10, 0x20, 0x30)
MOVER_RED = (0xE0, 0x40, 0x40)
OVERLAY_BLEND = (0x10 // 2, 0x20 // 2, 0x30 // 2)
FONT_PATH = Path("C:/Windows/Fonts/simhei.ttf")
SEEKS = [
    (0.0, 0, "preview_t0.0.png"),
    (0.5, 15, "preview_t0.5.png"),
    (1.0, 30, "preview_t1.0.png"),
    (1.9666667, 59, "preview_t1.9666667.png"),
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
    verdict = "PASS" if passed else "FAIL"
    print(f"[{verdict}] {name}: {detail}")
    return passed


def main() -> int:
    results: list[bool] = []

    frames = sorted(FRAMES_A.glob("frame_*.png"))
    results.append(
        check("frame_count", len(frames) == 60, f"{len(frames)} frames in {FRAMES_A}")
    )
    names = [f.name for f in frames]
    expected_names = [f"frame_{i:04d}.png" for i in range(60)]
    results.append(
        check(
            "frame_names",
            names == expected_names,
            f"first={names[0] if names else None} last={names[-1] if names else None}",
        )
    )

    dimensions = set()
    modes = set()
    alpha_values = set()
    for frame in frames:
        with Image.open(frame) as image:
            dimensions.add(image.size)
            modes.add(image.mode)
        alpha_values.add(int(load_rgba(frame)[:, :, 3].min()))
    results.append(
        check("dimensions", dimensions == {(WIDTH, HEIGHT)}, f"{sorted(dimensions)}")
    )
    results.append(
        check(
            "png_mode_and_opaque_alpha",
            modes == {"RGBA"} and alpha_values == {255},
            f"mode={sorted(modes)} min_alpha={sorted(alpha_values)}",
        )
    )

    frame0 = load_rgba(FRAMES_A / "frame_0000.png")
    frame15 = load_rgba(FRAMES_A / "frame_0015.png")
    frame30 = load_rgba(FRAMES_A / "frame_0030.png")
    frame59 = load_rgba(FRAMES_A / "frame_0059.png")

    # Background.
    bg = rgb_at(frame0, 5, 5)
    results.append(check("background", bg == BACKGROUND, f"pixel(5,5)={bg} expected={BACKGROUND}"))

    # 50% black overlay over the background at several interior points.
    overlay_samples = {
        (480, 30): rgb_at(frame0, 480, 30),
        (535, 75): rgb_at(frame0, 535, 75),
        (590, 120): rgb_at(frame0, 590, 120),
    }
    overlay_ok = all(rgb == OVERLAY_BLEND for rgb in overlay_samples.values())
    results.append(
        check(
            "alpha_overlay_50pct_black",
            overlay_ok,
            f"samples={overlay_samples} expected={OVERLAY_BLEND}",
        )
    )
    around = {
        (465, 75): rgb_at(frame0, 465, 75),
        (535, 10): rgb_at(frame0, 535, 10),
        (610, 75): rgb_at(frame0, 610, 75),
    }
    results.append(
        check(
            "outside_overlay_is_background",
            all(rgb == BACKGROUND for rgb in around.values()),
            f"samples={around}",
        )
    )

    # Moving rectangle: 60 + 440 * (frame / 60).
    mover_checks = {
        "frame0@(100,240)": (rgb_at(frame0, 100, 240), MOVER_RED),
        "frame15@(200,240)": (rgb_at(frame15, 200, 240), MOVER_RED),
        "frame30@(300,240)": (rgb_at(frame30, 300, 240), MOVER_RED),
        "frame59@(520,240)": (rgb_at(frame59, 520, 240), MOVER_RED),
        "frame59@(100,240)": (rgb_at(frame59, 100, 240), BACKGROUND),
    }
    results.append(
        check(
            "mover_fill",
            all(actual == expected for actual, expected in mover_checks.values()),
            f"{ {k: v[0] for k, v in mover_checks.items()} }",
        )
    )

    # Pure-red interior bbox per frame vs the linear timeline x = 60 + 440*t/2.
    max_left_error = 0
    max_right_error = 0
    bbox_y_bad = 0
    for index, frame in enumerate(frames):
        image = load_rgba(frame)
        mask = np.all(image[:, :, :3] == MOVER_RED, axis=2)
        ys, xs = np.nonzero(mask)
        if len(xs) == 0:
            max_left_error = 999
            continue
        x_start = 60.0 + 440.0 * (index / 60.0)
        expected_left = int(np.ceil(x_start - 1e-6))
        x_end = x_start + 80.0
        # A pixel is pure red only when fully covered. For an integer right
        # edge that is x_end - 1; for a fractional edge the pixel under the
        # edge is antialiased, so the last pure pixel is floor(x_end) - 1.
        if abs(x_end - round(x_end)) < 1e-4:
            expected_right = int(round(x_end)) - 1
        else:
            expected_right = int(np.floor(x_end)) - 1
        max_left_error = max(max_left_error, abs(int(xs.min()) - expected_left))
        max_right_error = max(max_right_error, abs(int(xs.max()) - expected_right))
        if int(ys.min()) != 220 or int(ys.max()) != 259:
            bbox_y_bad += 1
    results.append(
        check(
            "mover_linear_position_60_frames",
            max_left_error == 0 and max_right_error == 0 and bbox_y_bad == 0,
            f"max_left_error={max_left_error}px max_right_error={max_right_error}px "
            f"frames_with_wrong_y_bbox={bbox_y_bad}",
        )
    )

    # Text pixels: white glyphs in the two text bands must be present.
    def text_stats(image: np.ndarray, y0: int, y1: int, x0: int = 30, x1: int = 465) -> dict:
        region = image[y0:y1, x0:x1]
        whiteish = np.all(region[:, :, :3] > 200, axis=2)
        ys, xs = np.nonzero(whiteish)
        if len(xs) == 0:
            return {"white_pixels": 0, "bbox": None}
        return {
            "white_pixels": int(len(xs)),
            "bbox": [int(xs.min()) + x0, int(ys.min()) + y0, int(xs.max()) + x0, int(ys.max()) + y0],
        }

    title = text_stats(frame0, 40, 96)
    subtitle = text_stats(frame0, 96, 150)
    results.append(
        check(
            "chinese_title_pixels",
            title["white_pixels"] > 1000,
            f"white_pixels={title['white_pixels']} bbox={title['bbox']}",
        )
    )
    results.append(
        check(
            "mixed_ascii_chinese_subtitle_pixels",
            subtitle["white_pixels"] > 1000,
            f"white_pixels={subtitle['white_pixels']} bbox={subtitle['bbox']}",
        )
    )

    # Font coverage: the CJK characters must have distinct non-empty glyphs in
    # SimHei and must differ from .notdef (tested with definitely missing
    # emoji/private-use code points). This checks the font, not Lumina itself;
    # the rendered PNG crop is inspected separately.
    if FONT_PATH.exists():
        font = ImageFont.truetype(str(FONT_PATH), 36)
        cjk = "自动视频精确时间测试"
        glyphs = {}
        for char in cjk:
            mask = font.getmask(char, mode="L")
            glyphs[char] = (mask.size, bytes(mask))
        missing = {}
        for char in ("\U0001f600", "\ue000"):
            mask = font.getmask(char, mode="L")
            missing[char] = (mask.size, bytes(mask))
        distinct = len({value for value in glyphs.values()})
        non_empty = all(any(bytes_) for _, bytes_ in glyphs.values())
        differs_from_notdef = all(
            glyphs[char] != missing[bad] for char in cjk for bad in missing
        )
        results.append(
            check(
                "simhei_real_cjk_glyphs",
                distinct == len(cjk) and non_empty and differs_from_notdef,
                f"distinct_masks={distinct}/{len(cjk)} non_empty={non_empty} "
                f"differs_from_missing_notdef={differs_from_notdef}",
            )
        )
    else:
        results.append(check("simhei_font_present", False, f"missing {FONT_PATH}"))

    # Determinism: two sequential exports must be byte-identical.
    frames_b = sorted(FRAMES_B.glob("frame_*.png"))
    mismatched = []
    if len(frames_b) == len(frames):
        for frame_a, frame_b in zip(frames, frames_b):
            if sha256(frame_a) != sha256(frame_b):
                mismatched.append(frame_a.name)
    results.append(
        check(
            "repeat_sequential_byte_identical",
            len(frames_b) == 60 and not mismatched,
            f"compared={min(len(frames), len(frames_b))} mismatched={mismatched[:5]}",
        )
    )

    # Random seek (--preview) vs the sequential frame at the same frame time.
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

    passed = sum(1 for result in results if result)
    print(f"SUMMARY passed={passed} failed={len(results) - passed} total={len(results)}")
    return 0 if all(results) else 1


if __name__ == "__main__":
    raise SystemExit(main())
