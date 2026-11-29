"""Override only the dimensions of the stock VR photo target."""
import logging
from pathlib import Path

from pymhf.core.hooking import get_caller, manual_hook

import readback_probe
from photo_core import Settings
from vr_shutter import TARGET


class PhotoSizeTrial(readback_probe.PhotoReadbackProbe):
    __description__ = "Solo VR photo target size trial with readback verification"

    def __init__(self):
        super().__init__()
        self.settings = Settings(Path(__file__).with_name("photo_settings.json"))

    @get_caller
    @manual_hook("PhotoTexture714", offset=0x1877620, func_def=TARGET)
    def size(self, out, name, width, height, depth, fmt, flags, kind, descriptor):
        if self.size.caller_address() != 0x98CAC8 or (fmt, flags, kind) != (10, 0x1140, 2):
            return
        if self.mode.value != 5 or not self.scene.value:
            return
        w, h = self.settings.width, self.settings.height
        logging.getLogger("NMS.VRPhoto").info("Photo target size: %dx%d -> %dx%d", width, height, w, h)
        return out, name, w, h, depth, fmt, flags, kind, descriptor
