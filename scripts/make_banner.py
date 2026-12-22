#!/usr/bin/env python3
"""Generate the ANUBIS Core repo banner / GitHub social preview.

Dark/gold style matching assets/banner.svg: near-black background with a
warm amber glow, a geometric gold jackal head, the ANUBIS CORE wordmark,
"Local-first Rust voice engine", a gold waveform, and stack chips
(Rust, Whisper, realistic TTS, no hosted LLM).

Writes (1280x640 PNG, pure PIL, no other deps):
  assets/banner.png
  assets/social-preview.png
  .github/social-preview.png   (kept identical so the copies never drift)
"""
from __future__ import annotations

import math
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

W, H = 1280, 640
ROOT = Path(__file__).resolve().parent.parent
OUTPUTS = (
    ROOT / "assets" / "banner.png",
    ROOT / "assets" / "social-preview.png",
    ROOT / ".github" / "social-preview.png",
)

NEAR_BLACK = (5, 7, 12)
GOLD = (251, 191, 36)        # #fbbf24, same as banner.svg
GOLD_DARK = (146, 104, 10)
WHITE = (255, 255, 255)
SLATE = (226, 232, 240)

FONT_CANDIDATES_BOLD = (
    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
)
FONT_CANDIDATES_REG = (
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
)


def font(size: int, bold: bool = False) -> ImageFont.FreeTypeFont:
    for path in FONT_CANDIDATES_BOLD if bold else FONT_CANDIDATES_REG:
        if Path(path).exists():
            return ImageFont.truetype(path, size)
    return ImageFont.load_default(size=size)  # type: ignore[return-value]


def background() -> Image.Image:
    """Near-black canvas, warm radial glow right of centre, faint dot grid."""
    img = Image.new("RGB", (W, H), NEAR_BLACK)
    px = img.load()
    cx, cy = W * 0.69, H * 0.47
    max_d = math.hypot(W, H) * 0.62
    glow = (58, 42, 8)  # #3a2a08, banner.svg gradient centre
    for y in range(H):
        for x in range(W):
            t = max(0.0, 1.0 - math.hypot(x - cx, y - cy) / max_d)
            t = t * t
            px[x, y] = tuple(
                int(NEAR_BLACK[i] + (glow[i] - NEAR_BLACK[i]) * t) for i in range(3)
            )
    dr = ImageDraw.Draw(img, "RGBA")
    for gy in range(24, H, 48):
        for gx in range(24, W, 48):
            dr.ellipse([gx - 1, gy - 1, gx + 1, gy + 1], fill=(*GOLD, 26))
    return img


# Geometric jackal head, same outline as assets/banner.svg.
JACKAL = [
    (150, 470), (185, 360), (170, 190), (215, 90), (255, 210), (320, 120),
    (345, 235), (430, 300), (520, 345), (535, 375), (455, 385), (420, 430),
    (360, 445), (330, 520), (250, 520), (225, 470),
]
JACKAL_DETAILS = [
    [(215, 150), (240, 235), (205, 300)],
    [(320, 175), (335, 250), (300, 300)],
    [(225, 470), (330, 520)],
]


def draw_jackal(dr: ImageDraw.ImageDraw) -> None:
    dr.polygon(JACKAL, fill=(10, 12, 20, 255))
    dr.line([*JACKAL, JACKAL[0]], fill=(*GOLD, 255), width=5, joint="curve")
    for line in JACKAL_DETAILS:
        dr.line(line, fill=(*GOLD_DARK, 220), width=4, joint="curve")
    dr.ellipse([355, 300, 385, 318], fill=(*GOLD, 255))  # eye


def draw_waveform(dr: ImageDraw.ImageDraw, x: int, cy: int, width: int) -> None:
    heights = [20, 50, 80, 40, 90, 54, 74, 30, 86, 46,
               70, 34, 78, 50, 66, 26, 74, 42, 58, 30]
    bar_w, gap = 7, 13
    total = len(heights) * bar_w + (len(heights) - 1) * gap
    scale = min(1.0, width / total)
    bx = x
    for h in heights:
        hh = h * scale
        dr.rounded_rectangle(
            [bx, cy - hh / 2, bx + bar_w, cy + hh / 2],
            radius=bar_w // 2, fill=(*GOLD, 255),
        )
        bx += (bar_w + gap) * scale


def draw_chips(dr: ImageDraw.ImageDraw, x: int, y: int, labels: list[str]) -> None:
    chip_font = font(23)
    cx = x
    for label in labels:
        tw = dr.textlength(label, font=chip_font)
        box_w = tw + 36
        dr.rounded_rectangle(
            [cx, y, cx + box_w, y + 44], radius=22,
            fill=(16, 14, 8, 235), outline=(*GOLD_DARK, 255), width=2,
        )
        dr.text((cx + 18, y + 8), label, font=chip_font, fill=(*SLATE, 255))
        cx += box_w + 16


def main() -> None:
    img = background()
    dr = ImageDraw.Draw(img, "RGBA")

    draw_jackal(dr)

    text_x = 590
    dr.text((text_x, 132), "ANUBIS", font=font(104, bold=True), fill=(*WHITE, 255))
    dr.text((text_x + 4, 252), "CORE", font=font(104, bold=True), fill=(*GOLD, 255))
    dr.line([(text_x + 8, 392), (text_x + 170, 392)], fill=(*GOLD, 255), width=5)
    dr.text(
        (text_x + 8, 412), "Local-first Rust voice engine",
        font=font(37), fill=(*SLATE, 255),
    )
    draw_waveform(dr, text_x + 10, 505, 620)
    draw_chips(
        dr, text_x + 8, 562,
        ["Rust", "Whisper", "Realistic TTS", "No hosted LLM"],
    )

    for out in OUTPUTS:
        out.parent.mkdir(parents=True, exist_ok=True)
        img.save(out)
        print(f"wrote {out.relative_to(ROOT)} ({W}x{H})")


if __name__ == "__main__":
    main()
