"""Mark only the isolated photo camera for the matched Combine shader."""
import ctypes as C
import math
from pathlib import Path

from combine_probe import CombineProbe


class NoVignetteTrial(CombineProbe):
    __description__ = "Neutralize and measure the vignette on the tagged photo camera"
    capture_directory = Path(__file__).resolve().parents[2] / "build/no-vignette/captures"

    @staticmethod
    def tag_photo_clip(context):
        values = (C.c_float * 2).from_address(context + 0x3c)
        if not all(math.isfinite(v) and v > 0 for v in values) or values[0] >= values[1]:
            return
        # Change only the lowest eight mantissa bits of the private clip values.
        bits = (C.c_uint32 * 2).from_address(context + 0x3c)
        bits[0] = (bits[0] & ~255) | 91
        bits[1] = (bits[1] & ~255) | 167
