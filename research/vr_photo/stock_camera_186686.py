"""Stock VR photo target and native solo pause for supported Steam builds."""
import ctypes as C
import logging
import os
from pathlib import Path

from pymhf.core import _internal
from pymhf.core._types import FUNCDEF
from pymhf.core.hooking import get_caller, manual_hook

import pause_trial
import stock_pause_186686
from stock_builds import STOCK_RENDERERS, renderer_for_file
from photo_core import LAUNCH_RESOLUTION, Settings
from vr_shutter import P, I, SHUTTER, TARGET


log = logging.getLogger("NMS.VRPhoto")
# The non-injected SDK fixtures have no game process or executable path.
RENDERER = renderer_for_file(_internal.BINARY_PATH) if _internal.BINARY_PATH else next(iter(STOCK_RENDERERS.values()))


class StockCamera186686(pause_trial.PhotoPauseTrial):
    __description__ = "Stock VR camera, configurable photo resolution and solo pause (186686)"
    scene_slot = 0x6F71768
    mode_slot = 0x6EF5660
    photo_ui = 0x87F9E0 + 0x1EF60
    allow_slot = 0x5351A5B
    pause_flags = 0x6F7D004
    peer_slots = 0x95E968
    # Keep the shared guarded reads for the shutter. Hide the older build's
    # decorated polling method from pyMHF's hook discovery.
    update = None

    def __init__(self):
        super().__init__()
        self.native_pause_attempted = False
        here = Path(__file__).resolve().parent
        prepared = here.parent / "dll-photo-size.txt"
        resolution = os.environ.get(LAUNCH_RESOLUTION)
        if resolution is None and prepared.is_file():
            resolution = prepared.read_text(encoding="ascii").strip()
        self.settings = Settings(here / "photo_settings.json", _internal.BINARY_PATH, launch_resolution=resolution)
        log.info("Stock VR photo ready (186686): %dx%d (%s), vertical FOV %.2f",
                 self.settings.width, self.settings.height, self.settings.resolution_source, self.settings.fov)

    def local_photo(self, scene, states=(2,)):
        if not scene or self.scene.value != scene or self.mode.value != 5:
            return False
        state = I()
        return bool(self.read_field(scene + self.photo_ui + 0x9A4, state) and state.value in states
                    and self.scene.value == scene)

    @manual_hook("StockPhotoState186686", offset=0x98E3C0, func_def=FUNCDEF(None, [P, I]))
    def photo_state_changing(self, ui, next_state):
        if self.native_pause_attempted or not next_state or self.mode.value != 5:
            return
        scene = self.scene.value
        if not scene or ui != scene + self.photo_ui:
            return
        previous = I()
        if not self.read_field(ui + 0x9A4, previous) or previous.value != 0:
            return
        self.native_pause_attempted = True
        try:
            stock_pause_186686.install_on_photo_entry(_internal.BASE_ADDRESS)
        except (OSError, ValueError, RuntimeError):
            log.exception("Failed to install the native desktop photo pause decision")
        else:
            log.info("Native desktop photo pause decision installed on first entry")

    @manual_hook("StockPhotoState186686", offset=0x98E3C0, func_def=FUNCDEF(None, [P, I]),
                 detour_time="after")
    def photo_state_changed(self, ui, next_state):
        scene = self.scene.value
        if scene and ui == scene + self.photo_ui:
            state = I()
            if self.read_field(ui + 0x9A4, state) and state.value == next_state:
                self.photo_pause_changed(next_state == 2 and self.mode.value == 5)
                if next_state == 0:
                    log.info("Stock photo exited; engine pause request=%d", self.flags[1])

    @get_caller
    @manual_hook("PhotoTexture186686", offset=0x187A870, func_def=TARGET)
    def size(self, out, name, width, height, depth, fmt, flags, kind, descriptor):
        if self.size.caller_address() != 0x98DCF8 or (fmt, flags, kind) != (10, 0x1142, 2):
            return
        if self.mode.value != 5 or not self.scene.value:
            return
        w, h = self.settings.width, self.settings.height
        log.info("Photo target size: %dx%d -> %dx%d", width, height, w, h)
        return out, name, w, h, depth, fmt, flags, kind, descriptor

    @manual_hook("StockPhotoShutter186686", offset=0x9915F0, func_def=SHUTTER)
    def shutter(self, request):
        if self.scene.value and request == self.scene.value + self.photo_ui:
            self.shutter_started(request)
            log.info("Stock photo shutter observed; engine pause request=%d", self.flags[1])

    def shutter_started(self, request):
        pass

    @get_caller
    @manual_hook("PhotoReadback186686", offset=RENDERER.readback, func_def=FUNCDEF(P, [P, P, I, I, I]),
                 detour_time="after")
    def readback(self, texture, data, level, layer, flag):
        if self.readback.caller_address() != 0x99240E or not texture or not data or level or layer or flag:
            return
        dimensions = (C.c_int32 * 2)()
        if self.read_field(texture + 0x10, dimensions):
            log.info("Stock photo readback: %dx%d", *dimensions)
            self.observe_photo_pixels(texture, data, *dimensions)

    def observe_photo_pixels(self, texture, data, width, height):
        pass
