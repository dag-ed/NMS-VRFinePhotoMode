"""Observe photo UI transitions without relying on the SDK update argument."""
import ctypes as C
import logging
from time import monotonic

from nmspy.data.types import cGcApplication
from pymhf import Mod
from pymhf.core import _internal

from vr_shutter import PHOTO_UI


class PhotoStateProbe(Mod):
    __description__ = "Read-only VR photo UI transition test"
    scene_slot = 0x6F6C288
    mode_slot = 0x6EF0160
    photo_ui = PHOTO_UI

    def __init__(self):
        super().__init__()
        base = _internal.BASE_ADDRESS
        self.scene = C.c_void_p.from_address(base + self.scene_slot)
        self.mode = C.c_uint32.from_address(base + self.mode_slot)
        self.read = C.WinDLL("kernel32").ReadProcessMemory
        self.read.argtypes = [C.c_void_p, C.c_void_p, C.c_void_p, C.c_size_t,
                              C.POINTER(C.c_size_t)]
        self.read.restype = C.c_int
        self.last_state = None
        self.next_sample = 0

    @cGcApplication.Update.before
    def update(self, _unused):
        now = monotonic()
        if now < self.next_sample:
            return
        self.next_sample = now + 0.1
        scene = self.scene.value
        if not scene or self.mode.value != 5:
            return
        state = C.c_uint32()
        count = C.c_size_t()
        # Ask Windows to copy the field. A scene being unloaded may be unreadable.
        if not self.read(-1, scene + self.photo_ui + 0x9A4, C.byref(state),
                         C.sizeof(state), C.byref(count)):
            return
        if count.value != C.sizeof(state) or self.scene.value != scene:
            return
        active = state.value == 2
        if active != self.last_state:
            self.last_state = active
            logging.getLogger("NMS.VRPhoto").info("Photo UI observed: %s", "active" if active else "inactive")
