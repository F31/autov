"""Analyze HyperFrames snapshot PNGs for the G01 spike.

Usage: python analyze_frames.py <snapshot-dir>
Reads frame-*.png and prints measured pixels and moving-rectangle positions.
"""
from __future__ import annotations

import hashlib
import sys
from pathlib import Path

import numpy as np
from PIL import Image

EXPECTED_TIMES = {
    "frame-00-at-0s.png": 0.0,
    "frame-01-at-0.5s.png": 0.5,
    "frame-02-at-1s.png": 1.0,
    "frame-03-at-1.967s.png": 1.9666667,
}


def main() -> int:
    snapshot_dir = Path(sys.argv[1])
    for name, time_s in EXPECTED_TIMES.items():
        path = snapshot_dir / name
        image = Image.open(path)
        rgb = np.asarray(image.convert("RGB")).astype(np.int32)
        alpha = np.asarray(image.convert("RGBA"))[:, :, 3] if image.mode == "RGBA" else None
        h, w = rgb.shape[:2]

        def px(x: int, y: int) -> list[int]:
            return rgb[y, x].tolist()

        # Mover color mask: red channel high, green/blue low.
        mask = (rgb[:, :, 0] > 150) & (rgb[:, :, 1] < 130) & (rgb[:, :, 2] < 130)
        ys, xs = np.where(mask)
        if len(xs):
            bbox = (int(xs.min()), int(ys.min()), int(xs.max()), int(ys.max()))
            expected_x = 60.0 + 220.0 * time_s
            center_x = (bbox[0] + bbox[2]) / 2.0
        else:
            bbox = None
            expected_x = 60.0 + 220.0 * time_s
            center_x = None

        # Static text-region hash (top-left text block) across frames.
        text_region = rgb[40:150, 30:450]
        text_hash = hashlib.sha256(text_region.tobytes()).hexdigest()[:16]

        print(f"{name} time={time_s:.7f}")
        print(f"  size={w}x{h} mode={image.mode} alpha_min_max={None if alpha is None else (int(alpha.min()), int(alpha.max()))}")
        print(f"  background(10,350)={px(10, 350)} expected=[16,32,48]")
        print(f"  overlay(535,75)={px(535, 75)} expected_if_50%_black=[8,16,24]")
        print(f"  mover_center_px=({int(round(center_x)) if center_x is not None else None},240)={px(int(round(center_x)), 240) if center_x is not None else None} expected=[224,64,64]")
        print(f"  mover_bbox={bbox} center_x={center_x} expected_left={expected_x:.4f}")
        print(f"  title_white_pixels={(np.all(rgb[40:150, 30:450] >= 250, axis=2)).sum()} text_hash={text_hash}")

    # Compare static pixels outside the mover's vertical band (y 220..260) across frames.
    arrays = [np.asarray(Image.open(snapshot_dir / name).convert("RGB")).astype(np.int32) for name in EXPECTED_TIMES]
    base = arrays[0]
    for name, arr in zip(EXPECTED_TIMES, arrays[1:]):
        static_mask = np.ones((360, 640), dtype=bool)
        static_mask[220:260, :] = False
        diff = np.abs(arr - base)
        print(f"static-region diff frame0 vs {name}: max={int(diff[static_mask].max())} differing_pixels={(np.any(diff != 0, axis=2) & static_mask).sum()}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
