"""Compare CPU-side stage enable flags on the two pipelines before the photo draw."""
import ctypes as C
import logging

import retained_camera_trial
from vr_shutter import I, P, U


STAGES = ("Sky", "SkyClear", "SkyScratchPad", "VolumetricsForWorlds", "VolumetricsUPS",
          "VolumetricFog", "PlanetCloud", "CloudsForWorldsAsync", "CloudsForWorlds")
STAGE_ELEMENT = 0x384
STAGE_ENABLED = 0x387
log = logging.getLogger("NMS.VRPhoto")


class SkyStageTrial(retained_camera_trial.RetainedCameraTrial):
    __description__ = "Compare sky, atmospheric scattering and cloud stage flags at the shutter"

    def __init__(self):
        super().__init__()
        self.find_stage = C.CFUNCTYPE(I, P, U, C.c_char_p)(self.base + 0x1C43D0)
        self.stage_count = C.CFUNCTYPE(I, U, I)(self.base + 0x187A840)
        self.stage_parameter = C.CFUNCTYPE(I, U, I, I, I)(self.base + 0x187A8B0)

    def stage_flags(self, manager, pipeline):
        count = self.stage_count(pipeline, STAGE_ELEMENT)
        flags = {}
        for name in STAGES:
            index = self.find_stage(manager, pipeline, name.encode("ascii"))
            if 0 <= index < count:
                flags[name] = self.stage_parameter(pipeline, STAGE_ELEMENT, index, STAGE_ENABLED)
            else:
                flags[name] = None
        return flags

    def photo_pipeline(self, manager, current):
        selected = super().photo_pipeline(manager, current)
        if not selected or selected == current:
            log.info("Sky stage comparison unavailable: private camera not selected")
            return selected
        standard = self.stage_flags(manager, current)
        private = self.stage_flags(manager, selected)
        pairs = " ".join(f"{s}={standard[s]}/{private[s]}" for s in STAGES)
        log.info("Pre-draw sky stages (standard/private): %s", pairs)
        return selected
