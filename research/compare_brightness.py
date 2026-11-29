"""Decode same-shot brightness planes only when the diagnostic alpha pattern survives."""
from array import array
from functools import lru_cache
import math
from pathlib import Path
import struct
import sys
import tempfile
import zlib


@lru_cache(maxsize=1)
def half_values():
    return struct.unpack("<65536e", struct.pack("<65536H", *range(65536)))


def write_gray(path, width, height, scanlines):
    def chunk(kind, payload):
        return (struct.pack(">I", len(payload)) + kind + payload
                + struct.pack(">I", zlib.crc32(kind + payload)))
    header = struct.pack(">IIBBBBB", width, height, 16, 0, 0, 0, 0)
    path.write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
                     + chunk(b"IDAT", zlib.compress(scanlines, 3)) + chunk(b"IEND", b""))


def decode(raw, width=1920, height=1080, factor=False):
    before = bytearray()
    after = bytearray()
    lut = half_values()
    if raw.stat().st_size != width * height * 8:
        raise ValueError("Incomplete comparison readback")
    with raw.open("rb") as src:
        for y in range(height):
            words = array("H", src.read(width * 8))
            if sys.byteorder != "little":
                words.byteswap()
            pre = array("H")
            post = array("H")
            for x in range(width):
                i = x * 4
                alpha = lut[words[i + 3]]
                high_band = bool((x // 32) % 2) != factor
                base = 0.625 if high_band else 0.125
                prior = (alpha - base) * 4
                if not 0 <= prior <= 1:
                    raise ValueError(f"Diagnostic alpha absent or overwritten at ({x},{y}): {alpha}")
                lum = (0.2126 * lut[words[i]] + 0.7152 * lut[words[i+1]] + 0.0722 * lut[words[i+2]])
                if not math.isfinite(lum):
                    raise ValueError(f"Non-finite output at ({x},{y})")
                lum = max(0, lum)
                pre.append(round(65535 * prior))
                post.append(round(65535 * lum / (1 + lum)))
            if sys.byteorder == "little":
                pre.byteswap()
                post.byteswap()
            before.extend(b"\0" + pre.tobytes())
            after.extend(b"\0" + post.tobytes())
    dest = raw.with_suffix("")
    with tempfile.TemporaryDirectory(dir=raw.parent) as tmp:
        pair = Path(tmp) / "pair"
        pair.mkdir()
        write_gray(pair / ("factor.png" if factor else "before.png"), width, height, before)
        write_gray(pair / "after.png", width, height, after)
        pair.rename(dest)
    return dest


def finish(captures, log, factor=False):
    for raw in sorted(captures.glob("*.rgba16f")):
        if raw.with_suffix("").exists():
            continue
        try:
            print("Verified comparison:", decode(raw, factor=factor), file=log, flush=True)
        except (ValueError, OSError) as exc:
            print("Comparison unavailable:", raw.name, exc, file=log, flush=True)


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--factor", action="store_true")
    parser.add_argument("--neutralize", action="store_true")
    args = parser.parse_args()
    factor = args.factor or args.neutralize
    trial = "no-vignette" if args.neutralize else "vignette-factor" if factor else "combine-comparison"
    finish(Path(__file__).resolve().parents[1] / "build" / trial / "captures", sys.stdout, factor)
