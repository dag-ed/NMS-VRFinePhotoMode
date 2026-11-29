"""Recover the visible white glyphs from a desktop UI/shutter pair in the same frozen scene."""
import argparse
import json
from pathlib import Path

from PIL import Image


def prepare(display_path, shutter_path, box, pid, output):
    with Image.open(display_path) as display, Image.open(shutter_path) as shutter:
        sw, sh = display.size
        w, h = shutter.size
        if sw * h != sh * w:
            raise ValueError("The two captures must have the same aspect ratio and framing")
        left, top, right, bottom = box
        if not (0 <= left < right <= sw and 0 <= top < bottom <= sh):
            raise ValueError("Invalid glyph bounds")
        ui = display.convert("RGB").crop(box)
        scene = shutter.convert("RGB").resize(display.size, Image.Resampling.LANCZOS).crop(box)
    # The native strip is white over a dark backing. Estimate its coverage
    # from a clean exposure of the same scene, only inside the selected line.
    coverage = []
    for visible, background in zip(ui.getdata(), scene.getdata(), strict=True):
        gain = sorted((v-b)/max(1, 255-b) for v, b in zip(visible, background))[1]
        coverage.append(0 if gain < 0.065 else min(255, round(255*gain)))
    native = Image.frombytes("L", ui.size, bytes(coverage))
    x, y, end_x, end_y = [round(n*w/sw) for n in box]
    mask = native.resize((end_x-x, end_y-y), Image.Resampling.LANCZOS)
    if mask.getextrema()[1] < 180:
        raise ValueError("No bright glyphs in this pair")
    output.mkdir(parents=True, exist_ok=True)
    mask.save(output / "glyph-alpha.png")
    (output / "glyph-alpha.bin").write_bytes(mask.tobytes())
    config = {"pid": pid, "size": [w,h], "rect": [x,y,mask.width,mask.height]}
    tmp = output / "armed.tmp"
    tmp.write_text(json.dumps(config), encoding="utf-8")
    tmp.replace(output / "armed.json")
    print(config)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("display", type=Path)
    parser.add_argument("shutter", type=Path)
    parser.add_argument("--box", type=int, nargs=4, required=True, metavar=("LEFT","TOP","RIGHT","BOTTOM"))
    parser.add_argument("--pid", type=int, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    prepare(args.display, args.shutter, args.box, args.pid, args.output)
