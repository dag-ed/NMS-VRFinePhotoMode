"""Measure landmark motion between two same-size NMS photos (Pillow required)."""
import argparse
from math import sqrt
from operator import mul
from pathlib import Path

from PIL import Image


def find_landmark(first, second, box):
    """Coarse horizontal search, then refine locally at the original resolution."""
    x, y, width, height = box
    if (min(x, y) < 0 or min(width, height) < 24 or
            x + width > first.width or y + height > first.height):
        raise ValueError(f"Landmark must fit inside the image and be at least 24x24: {box}")

    def best(target, template, xs, ys):
        size = (min(20, template.width), min(20, template.height))
        def samples(region):
            return region.resize(size, Image.Resampling.BOX).tobytes()
        ref = samples(template)
        n = len(ref)
        total = sum(ref)
        variance = n * sum(map(mul, ref, ref)) - total * total
        if not variance:
            raise ValueError(f"Landmark lacks contrast: {box}")

        def score(point):
            a, b = point
            patch = samples(target.crop((a, b, a + template.width, b + template.height)))
            other = sum(patch)
            var = n * sum(map(mul, patch, patch)) - other * other
            if not var:
                return -2.0
            return (n * sum(map(mul, ref, patch)) - total * other) / sqrt(variance * var)
        points = ((a, b) for a in xs for b in ys
                  if 0 <= a <= target.width - template.width and 0 <= b <= target.height - template.height)
        return max(points, key=score)

    scale = 8
    small_a, small_b = first.reduce(scale), second.reduce(scale)
    sx, sy = x // scale, y // scale
    template = small_a.crop((sx, sy, sx + width // scale, sy + height // scale))
    cx, cy = best(small_b, template, range(small_b.width),
                  range(sy - 4, sy + 5))
    px, py = x + scale * (cx - sx), y + scale * (cy - sy)
    template = first.crop((x, y, x + width, y + height))
    a, b = best(second, template, range(px - scale, px + scale + 1),
                range(py - scale, py + scale + 1))
    return a - x, b - y


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("first", type=Path)
    parser.add_argument("second", type=Path)
    parser.add_argument("--landmark", type=int, required=True, action="append", nargs=4,
                        metavar=("X", "Y", "WIDTH", "HEIGHT"))
    args = parser.parse_args()
    with Image.open(args.first) as a, Image.open(args.second) as b:
        if a.size != b.size:
            parser.error("Photos must have equal pixel dimensions.")
        first, second = a.convert("L"), b.convert("L")
    for box in args.landmark:
        dx, dy = find_landmark(first, second, box)
        x, y, w, h = box
        rx, ry = find_landmark(second, first, (x + dx, y + dy, w, h))
        print(f"{x},{y} {w}x{h}: dx={dx:+d}, dy={dy:+d}; "
              f"round-trip error=({dx + rx:+d}, {dy + ry:+d}) px")


if __name__ == "__main__":
    main()
