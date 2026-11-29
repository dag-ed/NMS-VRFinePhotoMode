"""Classify the update argument without dereferencing it."""
import ctypes
import logging

from nmspy.data.types import cGcApplication
import update_slot


class PhotoUpdateArgument(update_slot.PhotoSceneSlot):
    __description__ = "VR load comparison with update argument classification"

    def __init__(self):
        super().__init__()
        self.seen = set()

    @cGcApplication.Update.before
    def update(self, app):
        super().update(app)
        address = ctypes.cast(app, ctypes.c_void_p).value or 0
        if address == 1:
            category = "one"
        elif address < 65536:
            category = "other low value"
        else:
            category = "above low range"
        if category not in self.seen:
            self.seen.add(category)
            logging.getLogger("NMS.VRPhoto").info("Update argument category: %s", category)
