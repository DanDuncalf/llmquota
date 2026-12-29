"""Build a multi-size Windows .ico (16, 24, 32, 48, 64 as BGRA DIB; 128, 256 as PNG).

Usage: py scripts/make-ico.py <out.ico> <src-128.png> [--size32 <src-32.png>]
"""

import argparse
import io
import struct
from pathlib import Path

from PIL import Image

SIZES = (16, 24, 32, 48, 64, 128, 256)
PNG_SIZES = {128, 256}


def encode_dib(img: Image.Image) -> bytes:
    w, h = img.size
    header = struct.pack(
        "<IIIHHIIIIII",
        40,  # biSize
        w,  # biWidth
        h * 2,  # biHeight (XOR + AND masks)
        1,  # biPlanes
        32,  # biBitCount
        0,  # biCompression (BI_RGB)
        w * h * 4,  # biSizeImage
        0,  # biXPelsPerMeter
        0,  # biYPelsPerMeter
        0,  # biClrUsed
        0,  # biClrImportant
    )
    pixels = img.load()
    xor_mask = bytearray()
    row_bytes = ((w + 31) // 32) * 4
    and_mask = bytearray()
    for y in range(h - 1, -1, -1):
        row_and = bytearray(row_bytes)
        for x in range(w):
            r, g, b, a = pixels[x, y]
            xor_mask.extend((b, g, r, a))
            if a == 0:
                row_and[x >> 3] |= 0x80 >> (x & 7)
        and_mask.extend(row_and)
    return header + bytes(xor_mask) + bytes(and_mask)


def encode_png(img: Image.Image) -> bytes:
    buf = io.BytesIO()
    img.save(buf, format="PNG", optimize=True)
    return buf.getvalue()


def main() -> None:
    parser = argparse.ArgumentParser(description="Generate a multi-size Windows .ico file from PNG(s).")
    parser.add_argument("out", type=Path, help="Output .ico path")
    parser.add_argument("src", type=Path, help="Primary PNG source (e.g. 128x128)")
    parser.add_argument("--size32", type=Path, default=None, help="Optional dedicated 32x32 PNG source")
    args = parser.parse_args()

    src_img = Image.open(args.src).convert("RGBA")
    src32_img = Image.open(args.size32).convert("RGBA") if args.size32 else None

    entries = []
    for size in SIZES:
        if size == 32 and src32_img is not None:
            frame = src32_img if src32_img.size == (32, 32) else src32_img.resize((32, 32), Image.Resampling.LANCZOS)
        elif src_img.size == (size, size):
            frame = src_img
        else:
            frame = src_img.resize((size, size), Image.Resampling.LANCZOS)
        payload = encode_png(frame) if size in PNG_SIZES else encode_dib(frame)
        entries.append((size, payload))

    header = struct.pack("<HHH", 0, 1, len(entries))
    offset = 6 + 16 * len(entries)
    dir_entries = bytearray()
    for size, payload in entries:
        dim = 0 if size == 256 else size
        dir_entries.extend(struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(payload), offset))
        offset += len(payload)

    args.out.parent.mkdir(parents=True, exist_ok=True)
    with args.out.open("wb") as f:
        f.write(header)
        f.write(dir_entries)
        for _, payload in entries:
            f.write(payload)


if __name__ == "__main__":
    main()
