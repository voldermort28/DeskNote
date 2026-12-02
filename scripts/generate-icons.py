#!/usr/bin/env python3
"""Generate crisp DeskNote macOS app icons (.png, .icns) and Menu Bar tray icon."""

import math
import os
import shutil
import struct
import subprocess
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ICONS_DIR = ROOT / "src-tauri" / "icons"


def encode_png(width: int, height: int, rgba: bytearray) -> bytes:
    def chunk(tag: bytes, data: bytes) -> bytes:
        crc = zlib.crc32(tag + data) & 0xFFFFFFFF
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", crc)

    raw = bytearray()
    stride = width * 4
    for y in range(height):
        raw.append(0)
        raw.extend(rgba[y * stride : (y + 1) * stride])

    compressed = zlib.compress(bytes(raw), level=9)
    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", compressed)
        + chunk(b"IEND", b"")
    )


def write_png(path: Path, width: int, height: int, rgba: bytearray) -> bytes:
    data = encode_png(width, height, rgba)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)
    return data


def write_icns(path: Path, png_by_size: dict[int, bytes]) -> None:
    entries = [
        (b"icp4", 16),
        (b"icp5", 32),
        (b"ic11", 32),
        (b"icp6", 64),
        (b"ic12", 64),
        (b"ic07", 128),
        (b"ic08", 256),
        (b"ic13", 256),
        (b"ic09", 512),
        (b"ic14", 512),
    ]
    body = bytearray()
    for tag, sz in entries:
        png_bytes = png_by_size[sz]
        body.extend(tag)
        body.extend(struct.pack(">I", len(png_bytes) + 8))
        body.extend(png_bytes)

    header = b"icns" + struct.pack(">I", len(body) + 8)
    path.write_bytes(header + bytes(body))


def clamp(v: float, lo: float = 0.0, hi: float = 1.0) -> float:
    return lo if v < lo else (hi if v > hi else v)


def smoothstep(edge0: float, edge1: float, x: float) -> float:
    t = clamp((x - edge0) / (edge1 - edge0))
    return t * t * (3.0 - 2.0 * t)


def rounded_rect_sdf(px: float, py: float, cx: float, cy: float, hw: float, hh: float, r: float) -> float:
    dx = abs(px - cx) - (hw - r)
    dy = abs(py - cy) - (hh - r)
    outside = math.hypot(max(dx, 0.0), max(dy, 0.0))
    inside = min(max(dx, dy), 0.0)
    return outside + inside - r


def blend(dst_r: float, dst_g: float, dst_b: float, dst_a: float,
          src_r: float, src_g: float, src_b: float, src_a: float):
    out_a = src_a + dst_a * (1.0 - src_a)
    if out_a <= 1e-6:
        return 0.0, 0.0, 0.0, 0.0
    out_r = (src_r * src_a + dst_r * dst_a * (1.0 - src_a)) / out_a
    out_g = (src_g * src_a + dst_g * dst_a * (1.0 - src_a)) / out_a
    out_b = (src_b * src_a + dst_b * dst_a * (1.0 - src_a)) / out_a
    return out_r, out_g, out_b, out_a


def render_app_icon(size: int) -> bytearray:
    buf = bytearray(size * size * 4)
    aa = 1.5 / size

    for y in range(size):
        ny = (y + 0.5) / size
        for x in range(size):
            nx = (x + 0.5) / size
            r, g, b, a = 0.0, 0.0, 0.0, 0.0

            # Soft drop shadow (clipped to match the folded corner silhouette)
            shadow_card = rounded_rect_sdf(nx, ny - 0.025, 0.5, 0.5, 0.40, 0.40, 0.12)
            shadow_fold = (nx - 0.64) + ((ny - 0.025) - 0.64) - 0.26
            shadow_d = max(shadow_card, shadow_fold)
            shadow_alpha = (1.0 - smoothstep(-0.02, 0.055, shadow_d)) * 0.26
            if shadow_alpha > 0.001:
                r, g, b, a = blend(r, g, b, a, 0.16, 0.11, 0.02, shadow_alpha)

            # Main sticky note card with bottom-right folded corner
            card_d = rounded_rect_sdf(nx, ny, 0.5, 0.5, 0.40, 0.40, 0.12)
            fold_diag = (nx - 0.64) + (ny - 0.64) - 0.26  # cuts bottom-right triangle
            note_d = max(card_d, fold_diag)
            note_alpha = 1.0 - smoothstep(-aa, aa, note_d)

            if note_alpha > 0.001:
                # Warm yellow paper gradient + top header strip
                if ny < 0.27:
                    nr, ng, nb = 0.996, 0.875, 0.345  # Rich Windows sticky header yellow
                else:
                    t = clamp((ny - 0.27) / 0.65)
                    nr = 1.0 - 0.015 * t
                    ng = 0.955 - 0.055 * t
                    nb = 0.72 - 0.14 * t

                # Subtle inner top highlight
                if 0.10 <= ny <= 0.12:
                    nr, ng, nb = min(1.0, nr + 0.04), min(1.0, ng + 0.04), min(1.0, nb + 0.05)

                # Subtle header divider
                if abs(ny - 0.27) < 0.006:
                    nr *= 0.93
                    ng *= 0.91
                    nb *= 0.86

                # Clean minimal note lines
                for line_y, line_w in [(0.40, 0.52), (0.51, 0.46), (0.62, 0.34)]:
                    line_d = rounded_rect_sdf(nx, ny, 0.22 + line_w * 0.5, line_y, line_w * 0.5, 0.022, 0.020)
                    la = (1.0 - smoothstep(-aa, aa, line_d)) * 0.26
                    if la > 0.001:
                        nr, ng, nb, _ = blend(nr, ng, nb, 1.0, 0.48, 0.36, 0.08, la)

                r, g, b, a = blend(r, g, b, a, nr, ng, nb, note_alpha)

            # Folded dog-ear corner flap
            flap_d = max(
                -(nx - 0.64),
                -(ny - 0.64),
                fold_diag,
            )
            flap_rounded = rounded_rect_sdf(nx, ny, 0.77, 0.77, 0.13, 0.13, 0.03)
            flap_final = max(flap_d, flap_rounded)
            flap_alpha = 1.0 - smoothstep(-aa, aa, flap_final)
            if flap_alpha > 0.001:
                # Flap shadow + slightly darker amber tint
                r, g, b, a = blend(r, g, b, a, 0.94, 0.78, 0.22, flap_alpha)

            idx = (y * size + x) * 4
            buf[idx] = int(clamp(r) * 255)
            buf[idx + 1] = int(clamp(g) * 255)
            buf[idx + 2] = int(clamp(b) * 255)
            buf[idx + 3] = int(clamp(a) * 255)

    return buf


def render_tray_template(size: int) -> bytearray:
    """Monochrome black-alpha template icon for macOS Menu Bar (adapts to Light/Dark)."""
    buf = bytearray(size * size * 4)
    aa = 1.4 / size

    for y in range(size):
        ny = (y + 0.5) / size
        for x in range(size):
            nx = (x + 0.5) / size

            outer = rounded_rect_sdf(nx, ny, 0.5, 0.5, 0.36, 0.36, 0.09)
            cut = (nx - 0.58) + (ny - 0.58) - 0.28
            shape = max(outer, cut)

            stroke = abs(shape) - 0.042
            alpha = 1.0 - smoothstep(-aa, aa, stroke)

            # Top sticky bar fill
            top_bar = max(shape, ny - 0.28)
            bar_alpha = 1.0 - smoothstep(-aa, aa, top_bar)
            alpha = max(alpha, bar_alpha)

            # Folded corner inner lines
            fold_h = rounded_rect_sdf(nx, ny, 0.72, 0.58, 0.13, 0.034, 0.02)
            fold_v = rounded_rect_sdf(nx, ny, 0.58, 0.72, 0.034, 0.13, 0.02)
            fold_alpha = max(
                1.0 - smoothstep(-aa, aa, max(fold_h, shape)),
                1.0 - smoothstep(-aa, aa, max(fold_v, shape)),
            )
            alpha = max(alpha, fold_alpha)

            # Two tiny text lines
            for ly, lw in [(0.44, 0.36), (0.58, 0.22)]:
                ld = rounded_rect_sdf(nx, ny, 0.26 + lw * 0.5, ly, lw * 0.5, 0.030, 0.025)
                alpha = max(alpha, 1.0 - smoothstep(-aa, aa, ld))

            idx = (y * size + x) * 4
            buf[idx] = 0
            buf[idx + 1] = 0
            buf[idx + 2] = 0
            buf[idx + 3] = int(clamp(alpha) * 255)

    return buf


def main() -> None:
    ICONS_DIR.mkdir(parents=True, exist_ok=True)

    # Remove any legacy iconset directory if present
    iconset = ICONS_DIR / "DeskNote.iconset"
    if iconset.exists():
        shutil.rmtree(iconset)

    # Render required resolutions once
    png_by_size: dict[int, bytes] = {}
    for sz in (16, 32, 64, 128, 256, 512):
        png_by_size[sz] = encode_png(sz, sz, render_app_icon(sz))

    # Core Tauri PNGs
    (ICONS_DIR / "32x32.png").write_bytes(png_by_size[32])
    (ICONS_DIR / "128x128.png").write_bytes(png_by_size[128])
    (ICONS_DIR / "128x128@2x.png").write_bytes(png_by_size[256])
    (ICONS_DIR / "icon.png").write_bytes(png_by_size[512])

    # Native macOS .icns bundle icon
    write_icns(ICONS_DIR / "icon.icns", png_by_size)

    # macOS Menu Bar template icon (44x44 for 22pt @2x Retina)
    write_png(ICONS_DIR / "tray-template.png", 44, 44, render_tray_template(44))

    print(f"Generated icons cleanly in {ICONS_DIR}")


if __name__ == "__main__":
    main()
