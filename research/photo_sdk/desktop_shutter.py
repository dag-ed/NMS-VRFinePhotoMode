"""NMS.py diagnostic mod for the standard desktop photo shutter, build 185034."""
import ctypes
import hashlib
import json
import math
import os
from pathlib import Path
from threading import get_native_id
from xml.etree import ElementTree

from nmspy.data.types import Engine
from pymhf import Mod
from pymhf.core import _internal
from pymhf.core._types import FUNCDEF
from pymhf.core.hooking import get_caller, manual_hook


GAME = Path(r"E:\SteamLibrary\steamapps\common\No Man's Sky\Binaries\NMS.exe")
if Path(_internal.BINARY_PATH) != GAME or hashlib.sha256(GAME.read_bytes()).hexdigest() != (
    "092236962ee050e419424699b5c343a0173f7773d5ad0866b7ec366d334c07d4"
):
    raise RuntimeError("Desktop shutter diagnostic requires stock build 185034.")
vault = Path(os.environ["LOCALAPPDATA"]) / "NMSPhotoSaveGuard"
session = json.loads((vault / "active.json").read_text(encoding="utf8"))
if (Path(session["source"]) != Path(os.environ["APPDATA"]) / "HelloGames/NMS"
        or not (vault / session["session"] / "original").is_dir()):
    raise RuntimeError("Requires the isolated test save.")
network = ElementTree.parse(GAME.parent / "SETTINGS/GCUSERSETTINGSDATA.MXML")
if [p.get("value") for p in network.findall("./Property[@name='Multiplayer']")] != ["false"]:
    raise RuntimeError("Requires multiplayer off.")

LOG = Path(__file__).resolve().parents[2] / "build/desktop-shutter-hw-714/sdk-shots.jsonl"
PHOTO_CALLBACK = FUNCDEF(None, [ctypes.c_void_p])


def record(event, **fields):
    with LOG.open("a", encoding="utf8") as stream:
        stream.write(json.dumps(dict(event=event, **fields)) + "\n")


class DesktopShutter(Mod):
    __description__ = "Hold the desktop camera still and translate only the second photo."

    def __init__(self):
        super().__init__()
        self.shots = 0
        self.active = {}
        record("loaded")

    @manual_hook("StockPhotoShutter714", offset=0x9903C0, func_def=PHOTO_CALLBACK)
    def enter_shutter(self, request):
        self.shots += 1
        self.active[get_native_id()] = self.shots
        record("enter", shot=self.shots)

    @get_caller
    @Engine.GetNodeAbsoluteTransMatrix.after
    def camera_for_photo(self, node, matrix):
        shot = self.active.get(get_native_id())
        if shot is None or self.camera_for_photo.caller_address() != 0x99064F:
            return
        # Only the copy returned to the stock photo callback is in scope.
        pose = matrix.contents
        right = (ctypes.c_float * 4).from_buffer(pose.right)
        position = (ctypes.c_float * 4).from_buffer(pose.pos)
        if not all(math.isfinite(x) for x in (*right, *position)):
            return
        if abs(sum(x*x for x in right[:3]) - 1) > 0.02:
            return
        before = list(position)
        if shot == 2:
            distance = ctypes.c_float(-1.6).value
            position[:] = [p + ctypes.c_float(r * distance).value for p, r in zip(before, right)]
        record("pose", shot=shot, before=before, after=list(position))
        self.active.pop(get_native_id(), None)

    @manual_hook("StockPhotoShutter714", offset=0x9903C0, func_def=PHOTO_CALLBACK, detour_time="after")
    def leave_shutter(self, request):
        self.active.pop(get_native_id(), None)
