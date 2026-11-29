"""Observe the stock screenshot completion callback alongside the shutter."""
import logging

from nmspy.data.types import cGcPhotoModeUI

import shutter_probe
from vr_shutter import PHOTO_UI


class PhotoShutterFinishedProbe(shutter_probe.PhotoShutterProbe):
    __description__ = "Solo photo pause, shutter and screenshot completion observation"

    @cGcPhotoModeUI.OnRenderScreenshotFinished.before
    def screenshot_finished(self, request):
        scene = self.scene.value
        if scene and request == scene + PHOTO_UI:
            logging.getLogger("NMS.VRPhoto").info("Stock screenshot render completion observed")
