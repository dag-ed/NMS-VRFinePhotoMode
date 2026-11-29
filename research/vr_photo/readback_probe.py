"""Record the dimensions and format of the stock photo readback."""
import ctypes as C
import logging
from threading import local

from nmspy.data.types import cGcPhotoModeUI
from pymhf.core._types import FUNCDEF
from pymhf.core.hooking import get_caller, manual_hook

import shutter_finished_probe
from vr_shutter import I, P, PHOTO_UI


class PhotoReadbackProbe(shutter_finished_probe.PhotoShutterFinishedProbe):
    __description__ = "Observe VR photo readback dimensions and format"

    def __init__(self):
        super().__init__()
        self.completion = local()

    @cGcPhotoModeUI.OnRenderScreenshotFinished.before
    def screenshot_finished(self, request):
        super().screenshot_finished(request)
        scene = self.scene.value
        self.completion.active = bool(scene and request == scene + PHOTO_UI)

    @cGcPhotoModeUI.OnRenderScreenshotFinished.after
    def end_completion(self, request):
        self.completion.active = False

    @get_caller
    @manual_hook("PhotoReadback714", offset=0x2E46BC0, func_def=FUNCDEF(P, [P, P, I, I, I]),
                 detour_time="after")
    def readback(self, texture, data, level, layer, flag):
        if not getattr(self.completion, "active", False) or self.readback.caller_address() != 0x9910EE:
            return
        if not texture or not data or level or layer or flag:
            return
        dimensions = (C.c_int32 * 2)()
        fmt = C.c_uint8()
        if self.read_field(texture + 0x10, dimensions) and self.read_field(texture + 1, fmt):
            logging.getLogger("NMS.VRPhoto").info("Stock photo readback: %dx%d format=%d",
                                                 *dimensions, fmt.value)
            self.observe_pixels(data, *dimensions, fmt.value)

    def observe_pixels(self, data, width, height, fmt):
        pass
