"""Analyze HyperFrames 1080p30 10s snapshot PNGs for the G01 spike.

Usage: python analyze_frames_1080p.py <snapshot-dir>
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
    "frame-01-at-2.5s.png": 2.5,
    "frame-02-at-5s.png": 5.0,
    "frame-03-at-9.967s.png": 9.9666667,
}
TEXT_REGION = (110, 1210, 140, 430)  # x0, x1, y0, y1
MOVER_BAND = (640, 800)


def expected_left(time_s: float) -> float:
    return 180.0 + (1500.0 - 180.0) * (time_s / 10.0)


def main() -> int:
    snapshot_dir = Path(sys.argv[1])
    first_rgb = None
    for name, time_s in EXPECTED_TIMES.items():
        path = snapshot_dir / name
        image = Image.open(path)
        rgb = np.asarray(image.convert("RGB")).astype(np.int32)
        if first_rgb is None:
            first_rgb = rgb
        h, w = rgb.shape[:2]

        mask = (rgb[:, :, 0] > 150) & (rgb[:, :, 1] < 130) & (rgb[:, :, 2] < 130)
        ys, xs = np.where(mask)
        if len(xs):
            bbox = (int(xs.min()), int(ys.min()), int(xs.max()), int(ys.max()))
            center_x = int(round((bbox[0] + bbox[2]) / 2.0))
        else:
            bbox = None
            center_x = None
        x0, x1, y0, y1 = TEXT_REGION
        text = rgb[y0:y1, x0:x1]
        text_hash = hashlib.sha256(text.tobytes()).hexdigest()[:16]
        white = int(np.all(text >= 250, axis=2).sum())

        print(f"{name} time={time_s:.7f}")
        print(f"  size={w}x{h} mode={image.mode}")
        print(f"  background(10,1050)={rgb[1050, 10].tolist()} expected=[16,32,48]")
        print(f"  overlay(1605,225)={rgb[225, 1605].tolist()} expected_if_50%_black=[8,16,24]")
        if center_x is not None:
            print(f"  mover_center_px=({center_x},720)={rgb[720, center_x].tolist()} expected=[224,64,64]")
        print(f"  mover_bbox={bbox} expected_left={expected_left(time_s):.4f}")
        print(f"  title_white_pixels={white} text_hash={text_hash}")

    for name, rgb in [(n, np.asarray(Image.open(snapshot_dir / n).convert("RGB")).astype(np.int32)) for n in EXPECTED_TIMES]:
        if name == next(iter(EXPECTED_TIMES)):
            continue
        static_mask = np.ones((1080, 1920), dtype=bool)
        static_mask[MOVER_BAND[0]:MOVER_BAND[1], :] = False
        diff = np.abs(rgb - first_rgb)
        print(
            f"static-region diff frame0 vs {name}: max={int(diff[static_mask].max())} "
            f"differing_pixels={int((np.any(diff != 0, axis=2) & static_mask).sum())}"
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
