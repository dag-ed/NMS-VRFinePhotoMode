"""Keep the tested solo pause and observe the game's photo shutter."""
import logging

from pymhf.core.hooking import manual_hook

import pause_trial
from vr_shutter import PHOTO_UI, SHUTTER


class PhotoShutterProbe(pause_trial.PhotoPauseTrial):
    __description__ = "Solo photo pause with read-only shutter observation"

    @manual_hook("StockPhotoShutter714", offset=0x9903C0, func_def=SHUTTER)
    def shutter(self, request):
        scene = self.scene.value
        if scene and request == scene + PHOTO_UI:
            logging.getLogger("NMS.VRPhoto").info("Stock photo shutter observed")
