"""Analyze the HyperFrames R1 text-probe snapshots.

Usage: python analyze_r1_text.py <snapshot-dir>
"""
from __future__ import annotations

import hashlib
import sys
from pathlib import Path

import numpy as np
from PIL import Image

EXPECTED_TIMES = {
    "frame-00-at-0s.png": 0.0,
    "frame-01-at-5s.png": 5.0,
    "frame-02-at-9.967s.png": 9.9666667,
}
WRAP_REGION = (100, 1450, 130, 560)  # x0, x1, y0, y1
EMOJI_REGION = (100, 1300, 580, 760)


def row_bands(mask: np.ndarray, y0: int, min_gap: int = 2) -> list[tuple[int, int]]:
    rows = np.where(mask.any(axis=1))[0]
    if len(rows) == 0:
        return []
    bands: list[tuple[int, int]] = []
    start = prev = int(rows[0])
    for row in rows[1:]:
        row = int(row)
        if row - prev > min_gap:
            bands.append((y0 + start, y0 + prev))
            start = row
        prev = row
    bands.append((y0 + start, y0 + prev))
    return bands


def band_stats(rgb: np.ndarray, x0: int, x1: int, y0: int, y1: int) -> tuple[int, int]:
    sub = rgb[y0:y1, x0:x1]
    bright = sub.max(axis=2) > 100
    cols = np.where(bright.any(axis=0))[0]
    if len(cols) == 0:
        return -1, -1
    return x0 + int(cols.min()), x0 + int(cols.max())


def main() -> int:
    snapshot_dir = Path(sys.argv[1])
    first_rgb = None
    for name, time_s in EXPECTED_TIMES.items():
        image = Image.open(snapshot_dir / name)
        rgb = np.asarray(image.convert("RGB")).astype(np.int32)
        if first_rgb is None:
            first_rgb = rgb
        h, w = rgb.shape[:2]
        print(f"{name} time={time_s:.7f} size={w}x{h} mode={image.mode}")
        print(f"  background(10,1050)={rgb[1050, 10].tolist()} expected=[16,32,48]")
        print(f"  overlay(1605,725)={rgb[725, 1605].tolist()} expected_if_50%_black=[8,16,24]")
        tx0, tx1, ty0, ty1 = WRAP_REGION
        wrap = rgb[ty0:ty1, tx0:tx1]
        bright = wrap.max(axis=2) > 100
        bands = row_bands(bright, ty0)
        print(f"  wrap_text_row_bands={bands} => {len(bands)} line(s)")
        for (b0, b1) in bands:
            left, right = band_stats(rgb, tx0, tx1, b0, b1 + 1)
            print(f"    band y={b0}..{b1} x={left}..{right} width={right - left + 1}")
        ex0, ex1, ey0, ey1 = EMOJI_REGION
        emoji = rgb[ey0:ey1, ex0:ex1]
        chroma = emoji.max(axis=2) - emoji.min(axis=2)
        chromatic = (chroma > 50) & (emoji.max(axis=2) > 80)
        ys, xs = np.where(emoji.max(axis=2) > 100)
        bbox = None if len(xs) == 0 else (ex0 + int(xs.min()), ex0 + int(xs.max()), ey0 + int(ys.min()), ey0 + int(ys.max()))
        print(f"  emoji_line_bbox={bbox} chromatic_pixels={int(chromatic.sum())} bright_pixels={int((emoji.max(axis=2) > 100).sum())}")
        if chromatic.any():
            colors, counts = np.unique(emoji[chromatic], axis=0, return_counts=True)
            top = sorted(zip(counts.tolist(), colors.tolist()), reverse=True)[:5]
            print(f"  emoji_top_chromatic_colors={top}")
        expected_left = 180.0 + 1320.0 * (time_s / 10.0)
        mover_center_x = int(round(expected_left + 120))
        mask = (rgb[:, :, 0] > 150) & (rgb[:, :, 1] < 130) & (rgb[:, :, 2] < 130)
        ys, xs = np.where(mask)
        if len(xs):
            print(f"  red_bbox={int(xs.min())},{int(ys.min())}..{int(xs.max())},{int(ys.max())} expected_left={expected_left:.4f}")
        print(f"  mover_pixel({mover_center_x},900)={rgb[900, mover_center_x].tolist()} expected=[224,64,64]")

    # Text regions should be static across the 10s clip (only mover animates).
    text_mask = np.ones((1080, 1920), dtype=bool)
    text_mask[790:930, :] = False  # exclude mover band
    for name in list(EXPECTED_TIMES)[1:]:
        rgb = np.asarray(Image.open(snapshot_dir / name).convert("RGB")).astype(np.int32)
        diff = np.abs(rgb - first_rgb)
        print(
            f"static-text-region diff frame0 vs {name}: max={int(diff[text_mask].max())} "
            f"differing_pixels={int((np.any(diff != 0, axis=2) & text_mask).sum())}"
        )
    # Describe the three snapshot files' full-image hashes for reproducibility.
    for name in EXPECTED_TIMES:
        print(name, hashlib.sha256((snapshot_dir / name).read_bytes()).hexdigest())
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
