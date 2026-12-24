import json
import struct
import sys
import zlib
from pathlib import Path


def read_png(path):
    data = Path(path).read_bytes()
    assert data[:8] == b"\x89PNG\r\n\x1a\n", f"not a png: {path}"
    pos = 8
    idat = bytearray()
    width = height = bit_depth = color_type = interlace = None
    while pos < len(data):
        length = struct.unpack(">I", data[pos:pos + 4])[0]
        kind = data[pos + 4:pos + 8]
        body = data[pos + 8:pos + 8 + length]
        pos += 12 + length
        if kind == b"IHDR":
            width, height, bit_depth, color_type, _, _, interlace = struct.unpack(">IIBBBBB", body)
        elif kind == b"IDAT":
            idat.extend(body)
        elif kind == b"IEND":
            break
    assert bit_depth == 8, f"unsupported bit depth {bit_depth}"
    assert interlace == 0, "interlaced png unsupported"
    channels = {0: 1, 2: 3, 3: 4, 4: 2, 6: 4}[color_type]
    raw = zlib.decompress(bytes(idat))
    stride = width * channels
    rows = []
    prev = bytearray(stride)
    offset = 0
    for _ in range(height):
        filter_type = raw[offset]
        offset += 1
        line = bytearray(raw[offset:offset + stride])
        offset += stride
        if filter_type == 1:
            for i in range(channels, stride):
                line[i] = (line[i] + line[i - channels]) & 0xFF
        elif filter_type == 2:
            for i in range(stride):
                line[i] = (line[i] + prev[i]) & 0xFF
        elif filter_type == 3:
            for i in range(stride):
                left = line[i - channels] if i >= channels else 0
                line[i] = (line[i] + ((left + prev[i]) >> 1)) & 0xFF
        elif filter_type == 4:
            for i in range(stride):
                a = line[i - channels] if i >= channels else 0
                b = prev[i]
                c = prev[i - channels] if i >= channels else 0
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pred = a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)
                line[i] = (line[i] + pred) & 0xFF
        rows.append(bytes(line))
        prev = line
    return width, height, channels, rows


def diff(base_path, next_path, threshold=8):
    if Path(base_path).read_bytes() == Path(next_path).read_bytes():
        return None
    w1, h1, c1, r1 = read_png(base_path)
    w2, h2, c2, r2 = read_png(next_path)
    if (w1, h1) != (w2, h2):
        return {"sizeMismatch": True, "before": [w1, h1], "after": [w2, h2]}
    changed = 0
    min_x, min_y, max_x, max_y = w1, h1, -1, -1
    for y in range(h1):
        a, b = r1[y], r2[y]
        if a == b and c1 == c2:
            continue
        for x in range(w1):
            ia, ib = x * c1, x * c2
            delta = max(abs(a[ia + k] - b[ib + k]) for k in range(3))
            alpha_delta = abs((a[ia + 3] if c1 == 4 else 255) - (b[ib + 3] if c2 == 4 else 255))
            if delta > threshold or alpha_delta > threshold:
                changed += 1
                if x < min_x: min_x = x
                if x > max_x: max_x = x
                if y < min_y: min_y = y
                if y > max_y: max_y = y
    total = w1 * h1
    return {
        "diffPixels": changed,
        "totalPixels": total,
        "diffRatio": round(changed / total * 100, 4),
        "bbox": [min_x, min_y, max_x, max_y] if changed else None
    }


def main():
    base_dir = Path(sys.argv[1])
    next_dir = Path(sys.argv[2])
    out_path = Path(sys.argv[3])
    report = {}
    names = sorted(p.name for p in base_dir.glob("*.png"))
    for name in names:
        other = next_dir / name
        if not other.exists():
            report[name] = {"missingInNext": True}
            continue
        result = diff(base_dir / name, other)
        report[name] = {"identical": result is None}
        if result is not None:
            report[name].update(result)
    new_only = sorted(p.name for p in next_dir.glob("*.png") if not (base_dir / p.name).exists())
    payload = {
        "schema": "autov.ui.visual-diff.v1",
        "base": str(base_dir).replace("\\", "/"),
        "next": str(next_dir).replace("\\", "/"),
        "threshold": 8,
        "files": report,
        "addedInNext": new_only
    }
    out_path.write_text(json.dumps(payload, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    changed = {k: v for k, v in report.items() if not v.get("identical")}
    print(f"compared={len(report)} identical={len(report) - len(changed)} changed={len(changed)} added={len(new_only)}")
    for k, v in changed.items():
        print(f"  {k}: {json.dumps(v, ensure_ascii=False)}")
    if new_only:
        print("  added:", ", ".join(new_only))


if __name__ == "__main__":
    main()
