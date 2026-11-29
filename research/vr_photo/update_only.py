"""Register only the production photo-mode state check for a VR loading test."""
from pymhf import Mod
from pymhf.core import _internal

import vr_shutter


class PhotoUpdateOnly(Mod):
    __description__ = "VR save-load comparison with the photo-mode state check"
    update = vr_shutter.VRShutter.update

    def __init__(self):
        super().__init__()
        self.base = _internal.BASE_ADDRESS
        self.session = vr_shutter.PhotoSession(None)
        self.targets = {}
        self.pending = set()
        self.ui_thread = None
