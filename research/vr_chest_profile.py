"""Opt-in release entry point for the local VR chest plate comparison."""
import ctypes as C
import logging
from pathlib import Path

import stock_effects_base
from stock_camera_186686 import RENDERER
from stock_builds import BUILD_186923, STOCK_RENDERERS
from vr_shutter import U


log = logging.getLogger("NMS.VRPhoto")
WATER_DIAGNOSTIC = Path(__file__).resolve().parents[1] / "water_diagnostic.enabled"


class StockEffects186686(stock_effects_base.StockEffects186686):
    def __init__(self):
        super().__init__()
        self.water_diagnostic = None
        if RENDERER != STOCK_RENDERERS[BUILD_186923]:
            log.warning("Unsupported VR chest armour build")
            return
        api = C.CDLL(str(Path(__file__).with_name("vr_chest_armour.dll")))
        api.install_vr_chest_armour.argtypes = []
        api.install_vr_chest_armour.restype = C.c_int
        status = api.install_vr_chest_armour()
        log.info("Local VR chest armour install status=%d", status)
        if WATER_DIAGNOSTIC.is_file():
            import photo_water_diagnostic

            self.water_diagnostic = photo_water_diagnostic
            log.info("Water diagnostic enabled for sized photo shutters")

    def copy_scene_state(self, source, destination, *, include_photo_variables=False):
        diagnostic = self.water_diagnostic
        trace = self.pending_restore
        if (not include_photo_variables or diagnostic is None or trace is None
                or (trace.source_pipeline, trace.pipeline) != (source, destination)):
            return super().copy_scene_state(source, destination, include_photo_variables=include_photo_variables)

        world = U()
        world_handle = world.value if self.read_field(trace.scene + 0x930E08, world) else 0
        source_before = diagnostic.read_state(self, source)
        world_before = source_before if world_handle == source else diagnostic.read_state(self, world_handle)
        before = diagnostic.read_state(self, destination)
        log.info("Water diagnostic shutter %s before copy: world=%s stock shutter=%s photo=%s",
                 trace.ticket, world_before, source_before, before)
        super().copy_scene_state(source, destination, include_photo_variables=True)
        log.info("Water diagnostic shutter %s after copy: photo=%s",
                 trace.ticket, diagnostic.read_state(self, destination))

    def observe_photo_pixels(self, texture, data, width, height):
        trace = self.dispatch_trace
        if (self.water_diagnostic is not None and trace is not None and trace.texture == texture
                and trace.activated and trace.pipeline != trace.source_pipeline
                and (width, height) == (self.settings.width, self.settings.height)):
            try:
                self.water_diagnostic.capture_readback(self, trace, data, width, height,
                                                       Path(__file__).with_name("logs"))
            except OSError:
                log.exception("Could not save the water shutter readback")
        super().observe_photo_pixels(texture, data, width, height)
