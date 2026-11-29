"""Solo VR trial using the game's photo pause request and simulation gate."""
import ctypes as C
import logging
from time import monotonic

from nmspy.data.types import cGcApplication
from pymhf.core import _internal

import photo_state_probe


class PhotoPauseTrial(photo_state_probe.PhotoStateProbe):
    __description__ = "Solo VR photo pause and resume trial"
    allow_slot = 0x534C48B
    pause_flags = 0x6F77B24
    peer_slots = 0x95E848

    def __init__(self):
        super().__init__()
        base = _internal.BASE_ADDRESS
        self.allow = C.c_uint8.from_address(base + self.allow_slot)
        self.flags = (C.c_uint8 * 7).from_address(base + self.pause_flags)
        self.owns_request = False

    def read_field(self, address, field):
        count = C.c_size_t()
        return (self.read(-1, address, C.byref(field), C.sizeof(field), C.byref(count))
                and count.value == C.sizeof(field))

    def solo_photo(self, scene, states=(2,)):
        if not scene or self.mode.value != 5 or not self.allow.value:
            return False
        state = C.c_uint32()
        if not self.read_field(scene + self.photo_ui + 0x9A4, state) or state.value not in states:
            return False
        slots = (C.c_void_p * 32)()
        if not self.read_field(scene + self.peer_slots, slots):
            return False
        peer = C.c_uint8()
        for slot in slots:
            if slot and (not self.read_field(slot + 0x9FC0, peer) or peer.value >= 2):
                return False
        return self.scene.value == scene

    @cGcApplication.Update.before
    def update(self, _unused):
        now = monotonic()
        if now < self.next_sample:
            return
        self.next_sample = now + 0.05
        eligible = self.solo_photo(self.scene.value) and not self.flags[4]
        if eligible:
            if not self.flags[1] and not self.flags[2] and self.flags[6]:
                self.flags[1] = 1
                if not self.owns_request:
                    logging.getLogger("NMS.VRPhoto").info("Solo photo pause requested")
                    self.photo_pause_changed(True)
                self.owns_request = True
        elif self.owns_request:
            self.flags[1] = 0
            self.owns_request = False
            logging.getLogger("NMS.VRPhoto").info("Solo photo pause released")
            self.photo_pause_changed(False)

    def photo_pause_changed(self, active):
        pass
