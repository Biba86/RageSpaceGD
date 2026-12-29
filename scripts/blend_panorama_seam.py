#!/usr/bin/env python3
"""blend_panorama_seam.py — Macht AI-Equirectangular-Bilder nahtlos.

KI-Modelle generieren nie eine echte Wrap-Naht (Spalte 0 passt nicht
zu Spalte W-1). Das Skript blendet die Naht region mit einem
Spiegel-Crossfade der linken Kante: fuer Sternfelder unsichtbar,
fuer Nebel weiche Uebergaenge. Optional: Lanczos-Upscale auf Zielgroesse.

Nutzung:
  python3 scripts/blend_panorama_seam.py --in roh.png --out final.png
  python3 scripts/blend_panorama_seam.py --in roh.png --out f.png --resize 8192x4096 --blend 1024
"""
import argparse
import sys

import numpy as np
from PIL import Image

Image.MAX_IMAGE_PIXELS = None


def smoothstep(t):
    return t * t * (3.0 - 2.0 * t)


def blend_seam(img, blend_width):
    """img: HxWx3 float32. Crossfade der letzten `blend_width` Spalten
    gegen die linke Kante, sodass Spalte W-1 gegen Spalte 0 stetig ist."""
    h, w, _ = img.shape
    n = min(blend_width, w // 2)
    # region[::-1]: Zeilenindex i=0 entspricht Spalte W-1 (Naht)
    region = img[:, w - n:w, :][:, ::-1, :]
    src = img[:, 0:n, :]                      # src[:, i] = Spalte i
    k = np.arange(n, dtype=np.float32)
    a = smoothstep(1.0 - k / (n - 1.0))       # a[0]=1 (Naht), a[n-1]=0
    a = a[None, :, None]
    blended = (1.0 - a) * region + a * src
    img[:, w - n:w, :] = blended[:, ::-1, :]
    return img


def main():
    ap = argparse.ArgumentParser(description="Panorama-Naht blenden")
    ap.add_argument("--in", dest="src", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--resize", default="", help="Zielgroesse WxH (Lanczos)")
    ap.add_argument("--blend", type=int, default=1024,
                    help="Crossfade-Breite in Pixeln (Default 1024)")
    ap.add_argument("--gamma", type=float, default=1.0,
                    help="Gamma >1 dunkelt Midtones/Shadows, Highlights (Sterne) bleiben hell")
    ap.add_argument("--sharpen", type=int, default=0,
                    help="Unsharp-Mask-Staerke in Prozent (0 = aus, typisch 100-150)")
    args = ap.parse_args()

    pil = Image.open(args.src).convert("RGB")
    if args.resize:
        tw, th = (int(v) for v in args.resize.lower().split("x"))
        pil = pil.resize((tw, th), Image.LANCZOS)
        print("Upscale:", args.src, "->", tw, "x", th)

    img = np.asarray(pil, dtype=np.float32)
    if args.gamma != 1.0:
        img = 255.0 * np.power(img / 255.0, args.gamma)
    img = blend_seam(img, args.blend)
    out = Image.fromarray(img.astype(np.uint8))
    if args.sharpen > 0:
        from PIL import ImageFilter
        out = out.filter(ImageFilter.UnsharpMask(radius=2.0, percent=args.sharpen, threshold=2))
    out.save(args.out, optimize=True)
    print("FERTIG:", args.out, out.size)
    return 0


if __name__ == "__main__":
    sys.exit(main())
