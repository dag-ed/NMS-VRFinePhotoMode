"""Give only the solo shutter its own mask-free VR pipeline resource."""
import ctypes as C
import logging

import no_vignette_trial
from vr_shutter import B, I, P, U


PIPELINE = b"PIPELINES/PHOTOMONO714.BIN"
log = logging.getLogger("NMS.VRPhoto")


class PrivateCameraTrial(no_vignette_trial.NoVignetteTrial):
    __description__ = "Solo photo camera with an independent mask-free VR pipeline"
    render_private = True

    def __init__(self):
        super().__init__()
        self.private = U()
        self.acquire = C.CFUNCTYPE(P, P, I, C.c_char_p, C.c_uint64, P, P)(self.base + 0x1879960)
        self.ready = C.CFUNCTYPE(B, U)(self.base + 0x1879C20)
        self.release = C.CFUNCTYPE(None, P)(self.base + 0x2DDB9E0)

    def photo_pause_changed(self, active):
        if active and not self.private.value:
            # Same type, flags and empty callback as the stock VR pipeline acquisition.
            callback = C.create_string_buffer(0x40)
            log.info("Private photo pipeline acquisition started")
            self.acquire(C.byref(self.private), 8, PIPELINE, 0, None, callback)
            log.info("Private photo pipeline requested: %d", self.private.value)
        elif not active and self.private.value:
            handle = self.private.value
            log.info("Private photo pipeline release started: %d", handle)
            self.release(C.byref(self.private))
            self.private.value = 0
            log.info("Private photo pipeline release returned: %d", handle)

    def photo_pipeline(self, manager, current):
        handle = self.private.value
        if handle and handle != current and self.ready(handle):
            if not self.render_private:
                self.camera_description = "independent mono, standard VR (allocation comparison)"
                log.info("Allocation comparison: private %d ready, rendering with standard VR %d", handle, current)
                return current
            self.camera_description = "independent mono, private mask-free VR pipeline"
            log.info("Private photo pipeline ready: %d (standard VR: %d)", handle, current)
            return handle
        self.camera_description = "independent mono, standard VR pipeline fallback"
        log.warning("Private photo pipeline unavailable: %d (standard VR: %d)", handle, current)
        return current
