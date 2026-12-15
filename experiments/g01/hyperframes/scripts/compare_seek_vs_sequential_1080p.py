"""Compare 1080p30 10s seek snapshots with sequential PNG-sequence frames.

Usage: python compare_seek_vs_sequential_1080p.py <snapshot-dir> <png-seq-dir>
"""
from __future__ import annotations

import sys
from pathlib import Path

import numpy as np
from PIL import Image

# snapshot name -> sequential frame index (0-based, frame i is at i/30 s)
PAIRS = {
    "frame-00-at-0s.png": 0,
    "frame-01-at-2.5s.png": 75,
    "frame-02-at-5s.png": 150,
    "frame-03-at-9.967s.png": 299,
}


def mover_bbox(rgb: np.ndarray) -> tuple[int, int, int, int] | None:
    mask = (rgb[:, :, 0] > 150) & (rgb[:, :, 1] < 130) & (rgb[:, :, 2] < 130)
    ys, xs = np.where(mask)
    if not len(xs):
        return None
    return int(xs.min()), int(ys.min()), int(xs.max()), int(ys.max())


def main() -> int:
    snapshot_dir = Path(sys.argv[1])
    seq_dir = Path(sys.argv[2])
    seq_files = sorted(seq_dir.glob("frame_*.png"))
    print(f"sequential_frame_count={len(seq_files)}")
    if len(seq_files) != 300:
        print("ERROR: expected 300 sequential frames")
        return 1

    for snap_name, idx in PAIRS.items():
        snap = Image.open(snapshot_dir / snap_name)
        seq = Image.open(seq_files[idx])
        snap_rgb = np.asarray(snap.convert("RGB")).astype(np.int32)
        seq_rgb = np.asarray(seq.convert("RGB")).astype(np.int32)
        diff = np.abs(snap_rgb - seq_rgb)
        print(
            f"{snap_name} vs {seq_files[idx].name}: snapshot_mode={snap.mode} seq_mode={seq.mode} "
            f"max_abs_diff={int(diff.max())} differing_pixels={int(np.any(diff != 0, axis=2).sum())}"
        )

    max_left_deviation = 0.0
    max_top_deviation = 0
    widths = set()
    heights = set()
    text_hashes = set()
    for index, seq_file in enumerate(seq_files):
        image = Image.open(seq_file)
        rgb = np.asarray(image.convert("RGB")).astype(np.int32)
        bbox = mover_bbox(rgb)
        if bbox is None:
            print(f"ERROR: no mover found in {seq_file.name}")
            return 1
        expected_left = 180.0 + 1320.0 * ((index / 30.0) / 10.0)
        max_left_deviation = max(max_left_deviation, abs(bbox[0] - expected_left))
        max_top_deviation = max(max_top_deviation, abs(bbox[1] - 660))
        widths.add(bbox[2] - bbox[0] + 1)
        heights.add(bbox[3] - bbox[1] + 1)
        if index in (0, 75, 150, 299):
            text = rgb[140:430, 110:1210]
            import hashlib

            text_hashes.add(hashlib.sha256(text.tobytes()).hexdigest()[:16])

    print(
        f"sequential_frames=300 mover_bbox_left max_abs_deviation_from_expected={max_left_deviation:.3f}px "
        f"top_deviation={max_top_deviation}px observed_bbox_sizes={sorted(widths)}x{sorted(heights)}"
    )
    for index in (0, 75, 150, 299):
        image = Image.open(seq_files[index])
        rgb = np.asarray(image.convert("RGB")).astype(np.int32)
        bbox = mover_bbox(rgb)
        expected_left = 180.0 + 1320.0 * ((index / 30.0) / 10.0)
        print(f"  frame_index={index} time={index/30.0:.7f}s bbox={bbox} expected_left={expected_left:.4f}")
    print(f"title_region_hashes_at_key_frames={sorted(text_hashes)}")
    alpha = np.asarray(Image.open(seq_files[0]).convert("RGBA"))[:, :, 3]
    print(f"frame_000001.png mode={Image.open(seq_files[0]).mode} alpha_range=({int(alpha.min())},{int(alpha.max())})")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
