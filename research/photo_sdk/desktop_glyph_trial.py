"""One-shot non-VR test: composite a measured native glyph strip before the stock JPEG encoder."""
import ctypes as C
import json
import logging
import os
from pathlib import Path
import struct

from pymhf import Mod
from pymhf.core import _internal
from pymhf.core._types import FUNCDEF
from pymhf.core.hooking import get_caller, manual_hook


ROOT = Path(__file__).resolve().parents[2]
TRIAL = ROOT / "build/glyph-check"
import sys
sys.path.insert(0, str(ROOT / "research/vr_photo"))
from stock_builds import renderer_for_file

GAME = Path(r"E:\SteamLibrary\steamapps\common\No Man's Sky\Binaries\NMS.exe")
if Path(_internal.BINARY_PATH) != GAME:
    raise ValueError("Unexpected game")
RENDERER = renderer_for_file(GAME)
P = C.c_void_p
I = C.c_int32
RGBA = struct.Struct("<4e")
log = logging.getLogger("NMS.GlyphTrial")


class DesktopGlyphTrial(Mod):
    __description__ = "Apply the current session's desktop glyph mask to one stock photo"

    def __init__(self):
        super().__init__()
        self.used = False

    @get_caller
    @manual_hook("GlyphStockReadback", offset=RENDERER.readback, func_def=FUNCDEF(P, [P, P, I, I, I]),
                 detour_time="after")
    def readback(self, texture, data, level, layer, flag):
        if (self.used or self.readback.caller_address() != 0x99240E
                or not texture or not data or level or layer or flag):
            return
        if C.c_ubyte.from_address(texture + 1).value != 10:
            return
        w, h = (I * 2).from_address(texture + 0x10)
        config = TRIAL / "armed.json"
        if not config.exists():
            return
        desc = json.loads(config.read_text(encoding="utf-8"))
        if desc["pid"] != os.getpid() or desc["size"] != [w, h]:
            log.warning("Skipping glyph overlay for %dx%d", w, h)
            return
        x, y, width, height = desc["rect"]
        if not (0 <= x < w and 0 <= y < h and 0 < width <= w - x and 0 < height <= h - y):
            return
        mask = (TRIAL / "glyph-alpha.bin").read_bytes()
        if len(mask) != width * height:
            return
        self.used = True
        changed = 0
        for row in range(height):
            pixels = (C.c_ubyte * (width * RGBA.size)).from_address(data + ((y + row) * w + x) * RGBA.size)
            for col, opacity in enumerate(mask[row*width:(row+1)*width]):
                if not opacity:
                    continue
                f = opacity / 255
                off = col * RGBA.size
                r, g, b, a = RGBA.unpack_from(pixels, off)
                RGBA.pack_into(pixels, off, r+(1-r)*f, g+(1-g)*f, b+(1-b)*f, a)
                changed += 1
        log.info("Native stock photo readback %dx%d: composited %d glyph pixels at %d,%d",
                 w, h, changed, x, y)
