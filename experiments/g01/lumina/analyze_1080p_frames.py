#!/usr/bin/env python3
"""Pixel checks for the G01 Lumina 1080p30 10s spike evidence.

Reads ./renders/1080p10s/skia/ produced by lumina-cli 0.5.0 and prints a
deterministic pass/fail report. Every number comes from the PNGs on disk.
"""

from __future__ import annotations

import hashlib
from pathlib import Path

import numpy as np
from PIL import Image, ImageFont

BASE = Path(__file__).resolve().parent
SKIA = BASE / "renders" / "1080p10s" / "skia"
FRAMES_A = SKIA / "seq_a"
FRAMES_B = SKIA / "seq_b"
PREVIEWS = SKIA / "previews"

WIDTH, HEIGHT = 1920, 1080
FRAME_COUNT = 300
BACKGROUND = (0x10, 0x20, 0x30)
MOVER_RED = (0xE0, 0x40, 0x40)
OVERLAY_BLEND = (0x10 // 2, 0x20 // 2, 0x30 // 2)
FONT_PATH = Path("C:/Windows/Fonts/simhei.ttf")
SEEKS = [
    (0.0, 0, "preview_t0.0.png"),
    (2.5, 75, "preview_t2.5.png"),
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
    verdict = "PASS" if passed else "FAIL"
    print(f"[{verdict}] {name}: {detail}")
    return passed


def main() -> int:
    results: list[bool] = []

    frames = sorted(FRAMES_A.glob("frame_*.png"))
    results.append(
        check("frame_count", len(frames) == FRAME_COUNT, f"{len(frames)} frames in {FRAMES_A}")
    )
    names = [f.name for f in frames]
    expected_names = [f"frame_{i:04d}.png" for i in range(FRAME_COUNT)]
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
    max_left_error = 0
    max_right_error = 0
    bbox_y_bad = 0
    frames_without_red = []
    for index, frame in enumerate(frames):
        with Image.open(frame) as image:
            dimensions.add(image.size)
            modes.add(image.mode)
        rgba = load_rgba(frame)
        min_alpha = min(min_alpha, int(rgba[:, :, 3].min()))
        mask = np.all(rgba[:, :, :3] == MOVER_RED, axis=2)
        ys, xs = np.nonzero(mask)
        if len(xs) == 0:
            frames_without_red.append(index)
            continue
        x_start = 180.0 + 1320.0 * (index / 300.0)
        expected_left = int(np.ceil(x_start - 1e-6))
        x_end = x_start + 240.0
        if abs(x_end - round(x_end)) < 1e-4:
            expected_right = int(round(x_end)) - 1
        else:
            expected_right = int(np.floor(x_end)) - 1
        max_left_error = max(max_left_error, abs(int(xs.min()) - expected_left))
        max_right_error = max(max_right_error, abs(int(xs.max()) - expected_right))
        if int(ys.min()) != 660 or int(ys.max()) != 779:
            bbox_y_bad += 1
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
    results.append(
        check(
            "mover_linear_position_300_frames",
            max_left_error == 0
            and max_right_error == 0
            and bbox_y_bad == 0
            and not frames_without_red,
            f"max_left_error={max_left_error}px max_right_error={max_right_error}px "
            f"frames_with_wrong_y_bbox={bbox_y_bad} frames_without_red={frames_without_red[:5]}",
        )
    )

    frame0 = load_rgba(FRAMES_A / "frame_0000.png")
    frame75 = load_rgba(FRAMES_A / "frame_0075.png")
    frame150 = load_rgba(FRAMES_A / "frame_0150.png")
    frame299 = load_rgba(FRAMES_A / "frame_0299.png")

    bg = rgb_at(frame0, 10, 10)
    results.append(
        check("background", bg == BACKGROUND, f"pixel(10,10)={bg} expected={BACKGROUND}")
    )

    overlay_samples = {
        (1450, 90): rgb_at(frame0, 1450, 90),
        (1600, 225): rgb_at(frame0, 1600, 225),
        (1780, 360): rgb_at(frame0, 1780, 360),
    }
    results.append(
        check(
            "alpha_overlay_50pct_black",
            all(rgb == OVERLAY_BLEND for rgb in overlay_samples.values()),
            f"samples={overlay_samples} expected={OVERLAY_BLEND}",
        )
    )
    around = {
        (1400, 225): rgb_at(frame0, 1400, 225),
        (1600, 50): rgb_at(frame0, 1600, 50),
        (1820, 225): rgb_at(frame0, 1820, 225),
    }
    results.append(
        check(
            "outside_overlay_is_background",
            all(rgb == BACKGROUND for rgb in around.values()),
            f"samples={around}",
        )
    )

    mover_checks = {
        "frame0@(200,720)": (rgb_at(frame0, 200, 720), MOVER_RED),
        "frame75@(600,720)": (rgb_at(frame75, 600, 720), MOVER_RED),
        "frame150@(900,720)": (rgb_at(frame150, 900, 720), MOVER_RED),
        "frame299@(1600,720)": (rgb_at(frame299, 1600, 720), MOVER_RED),
        "frame299@(200,720)": (rgb_at(frame299, 200, 720), BACKGROUND),
    }
    results.append(
        check(
            "mover_fill",
            all(actual == expected for actual, expected in mover_checks.values()),
            f"{ {k: v[0] for k, v in mover_checks.items()} }",
        )
    )

    def text_stats(image: np.ndarray, y0: int, y1: int, x0: int = 100, x1: int = 1380) -> dict:
        region = image[y0:y1, x0:x1]
        whiteish = np.all(region[:, :, :3] > 200, axis=2)
        ys, xs = np.nonzero(whiteish)
        if len(xs) == 0:
            return {"white_pixels": 0, "bbox": None}
        return {
            "white_pixels": int(len(xs)),
            "bbox": [int(xs.min()) + x0, int(ys.min()) + y0, int(xs.max()) + x0, int(ys.max()) + y0],
        }

    title = text_stats(frame0, 140, 300)
    subtitle = text_stats(frame0, 300, 440)
    results.append(
        check(
            "chinese_title_pixels",
            title["white_pixels"] > 5000,
            f"white_pixels={title['white_pixels']} bbox={title['bbox']}",
        )
    )
    results.append(
        check(
            "mixed_ascii_chinese_subtitle_pixels",
            subtitle["white_pixels"] > 5000,
            f"white_pixels={subtitle['white_pixels']} bbox={subtitle['bbox']}",
        )
    )

    if FONT_PATH.exists():
        font = ImageFont.truetype(str(FONT_PATH), 108)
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

    passed = sum(1 for result in results if result)
    print(f"SUMMARY passed={passed} failed={len(results) - passed} total={len(results)}")
    return 0 if all(results) else 1


if __name__ == "__main__":
    raise SystemExit(main())
