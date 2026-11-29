"""Render the stock screenshot target with the isolated desktop photo camera."""
import logging
from threading import get_native_id

from pymhf.core import _internal
from pymhf.core.hooking import manual_hook

import photo_size_trial
import vr_shutter as vr


class MonoCameraTrial(photo_size_trial.PhotoSizeTrial):
    __description__ = "Solo pause and widescreen independent photo camera"
    render = vr.VRShutter.render
    photo_pipeline = vr.VRShutter.photo_pipeline
    camera_description = "independent desktop"

    def __init__(self):
        super().__init__()
        self.base = _internal.BASE_ADDRESS
        vr.bind_photo_camera(self, self.base)
        self.session = vr.PhotoSession(self.settings)
        self.shots = {}

    @manual_hook("StockPhotoShutter714", offset=0x9903C0, func_def=vr.SHUTTER)
    def shutter(self, request):
        super().shutter(request)
        scene = self.scene.value
        if not scene or request != scene + vr.PHOTO_UI or not self.solo_photo(scene):
            return
        target = vr.U()
        if not self.read_field(request + 0x70, target):
            return
        self.session.update(request, 5, 2, False)
        self.shots[get_native_id()] = dict(request=request, target=target.value, group=0)

    @manual_hook("StockPhotoShutter714", offset=0x9903C0, func_def=vr.SHUTTER, detour_time="after")
    def finish_shutter(self, request):
        shot = self.shots.pop(get_native_id(), None)
        if shot:
            if shot["group"]:
                self.retire(shot["group"], 0)
            logging.getLogger("NMS.VRPhoto").info("Photo camera selected: %s",
                                                 self.camera_description if shot.get("rendered") else "stock")
