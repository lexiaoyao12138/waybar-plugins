#!/usr/bin/env python3
"""Generate the shared nine-slice shadow; Pillow is needed only to regenerate.

Geometry matches Style.qml: 18px fourth-order corners, 28px blur,
12px vertical offset and #c2000000. The centre is cut out so translucent
cards retain their original colour. Oversampling smooths the inner edge.
"""
from pathlib import Path
import math
from PIL import Image, ImageChops, ImageDraw, ImageFilter


def generate():
    scale = 4
    # Keep opposite blurred edges from affecting each other.
    size, radius, extent, offset, softness = 192, 18, 42, 12, 28
    width = (size + extent * 2) * scale
    mask = Image.new("L", (width, width))
    points = []
    left, top = extent, extent - offset
    for corner, (cx, cy) in enumerate(((left + size - radius, top + radius),
                                     (left + size - radius, top + size - radius),
                                     (left + radius, top + size - radius),
                                     (left + radius, top + radius))):
        for step in range(65):
            angle = (corner - 1 + step / 64) * math.pi / 2
            dx, dy = math.cos(angle), math.sin(angle)
            norm = (dx ** 4 + dy ** 4) ** 0.25
            points.append(((cx + radius * dx / norm) * scale,
                           (cy + radius * dy / norm) * scale))
    ImageDraw.Draw(mask).polygon(points, fill=255)
    shifted = Image.new("L", mask.size)
    shifted.paste(mask, (0, offset * scale))
    shadow = shifted.filter(ImageFilter.GaussianBlur(softness * scale / 2))
    shadow = ImageChops.multiply(shadow, ImageChops.invert(mask))
    shadow = shadow.point(lambda alpha: round(alpha * 194 / 255))
    image = Image.new("RGBA", mask.size)
    image.putalpha(shadow)
    image = image.resize((width // scale, width // scale), Image.Resampling.LANCZOS)
    target = Path(__file__).resolve().parent.parent / "qml/qs/Ui/popup-shadow.png"
    image.save(target)


if __name__ == "__main__":
    generate()
