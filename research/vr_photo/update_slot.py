"""Read only the image-relative scene pointer slot during the update callback."""
import ctypes
import logging

from nmspy.data.types import cGcApplication
from pymhf import Mod
from pymhf.core import _internal


class PhotoSceneSlot(Mod):
    __description__ = "VR load comparison with one scene-slot read"

    def __init__(self):
        super().__init__()
        self.slot = ctypes.c_void_p.from_address(_internal.BASE_ADDRESS + 0x6F6C288)
        self.reported = False

    @cGcApplication.Update.before
    def update(self, app):
        data = self.slot.value
        if not self.reported:
            self.reported = True
            logging.getLogger("NMS.VRPhoto").info("First scene-slot read completed (populated=%s)", bool(data))
