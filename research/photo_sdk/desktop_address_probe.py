"""Observe the values consumed by the desktop photo overlay on the tested Steam build."""
import ctypes as C
from datetime import datetime, timezone
from hashlib import file_digest
import json
import os
from pathlib import Path
from threading import get_native_id

from pymhf import Mod
from pymhf.core import _internal
from pymhf.core._types import FUNCDEF
from pymhf.core.hooking import get_caller, manual_hook


GAME = Path(r"E:\SteamLibrary\steamapps\common\No Man's Sky\Binaries\NMS.exe")
if Path(_internal.BINARY_PATH) != GAME:
    raise ValueError("Expected the installed desktop game")
with GAME.open("rb") as stream:
    if file_digest(stream, "sha256").hexdigest() != "966bad4d8a665dd65a593c5e55f0a8e8b5029ffaae176f016c4b283a46630075":
        raise ValueError("Photo overlay layout has not been verified for this build")

OUTPUT = Path(__file__).resolve().parents[2] / "build/photo-address" / f"native-{os.getpid()}.jsonl"
P = C.c_void_p


def record(event, **fields):
    with OUTPUT.open("a", encoding="utf-8") as stream:
        stream.write(json.dumps(dict(time=datetime.now(timezone.utc).isoformat(), event=event,
                                     **fields), ensure_ascii=False) + "\n")


class DesktopAddressProbe(Mod):
    __description__ = "Observe the native photo-mode rune strip and localized galaxy label"

    def __init__(self):
        super().__init__()
        self.pending = {}
        self.callers = set()
        self.last = None
        record("ready")

    @get_caller
    @manual_hook("PhotoGalaxyLabel", offset=0x1385AA0,
                 func_def=FUNCDEF(P, [C.c_int32, C.c_ubyte, P, P]), detour_time="after")
    def galaxy(self, index, option, primary, fallback):
        caller = self.galaxy.caller_address()
        self.trace_caller("galaxy", caller)
        if caller != 0x98E20E:
            return
        # The GALAXYTEXT caller picks the first non-empty 128-byte UTF-8 buffer.
        thread = get_native_id()
        self.pending.pop(thread, None)
        for ptr in (primary, fallback):
            if ptr:
                label = C.string_at(ptr, 127).split(b"\0", 1)[0]
                if label:
                    self.pending[thread] = (index, label.decode("utf-8"))
                    if self.last is None:
                        record("galaxy_text", index=index, text=self.pending[thread][1])
                    break

    @get_caller
    @manual_hook("PhotoOverlayRunes", offset=0x8207E0,
                 func_def=FUNCDEF(C.c_ubyte, [C.c_uint64, P]), detour_time="after")
    def runes(self, address, vector, _result_):
        caller = self.runes.caller_address()
        self.trace_caller("runes", caller)
        if caller != 0x98E241:
            return
        galaxy = self.pending.pop(get_native_id(), None)
        if not galaxy or not vector or not _result_:
            self.last = None
            return
        # The following native loop reads exactly 12 bytes from this vector.
        ptr = P.from_address(vector + 8).value
        if not ptr:
            return
        values = list(C.string_at(ptr, 12))
        if any(value > 15 for value in values):
            return
        entry = dict(glyphs="".join(format(v, "X") for v in values), slots=values,
                     galaxy=galaxy[1], galaxy_index=galaxy[0], universe_address=f"{address:016X}")
        if entry != self.last:
            record("native_overlay", **entry)
        self.last = entry

    @manual_hook("PhotoAddressShutter", offset=0x9915F0, func_def=FUNCDEF(None, [P]))
    def shutter(self, request):
        record("stock_shutter", last_overlay=self.last)

    def trace_caller(self, name, caller):
        key = (name, caller)
        if key not in self.callers and len(self.callers) < 32:
            self.callers.add(key)
            record("caller", routine=name, caller=hex(caller))
