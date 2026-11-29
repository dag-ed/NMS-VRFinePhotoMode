"""The SteamVR compositor draws the guide, outside the game's photo target."""
import ctypes as C
import logging
from math import isfinite
from pathlib import Path


class PhotoFrame:
    def __init__(self):
        self.api = C.CDLL(str(Path(__file__).with_suffix(".dll")))
        vector = C.POINTER(C.c_float)
        self.api.photo_eye.argtypes = [vector]
        self.api.show_frame.argtypes = [vector, C.c_float, C.c_float]
        self.api.hide_frame.argtypes = []
        for function in (self.api.photo_eye, self.api.show_frame, self.api.hide_frame):
            function.restype = C.c_int
        self.origin = (C.c_float * 3)()
        self.visible = False

    def enter(self, settings, menu_visible=True):
        eye = self.api.photo_eye(self.origin)
        if eye not in (0, 1):
            raise RuntimeError("SteamVR eye transform unavailable")
        self.set_visible(settings, menu_visible)
        return ("left", "right")[eye]

    def set_visible(self, settings, menu_visible):
        visible = settings.show_frame and menu_visible
        if visible == self.visible:
            return
        if visible:
            result = self.api.show_frame(self.origin, settings.fov, settings.width / settings.height)
            if result:
                logging.getLogger("NMS.VRPhoto").warning("SteamVR could not show the frame (%s)", result)
                return
            self.visible = True
        else:
            self.leave()

    def leave(self):
        result = self.api.hide_frame()
        if result:
            raise RuntimeError(f"SteamVR could not remove the frame ({result})")
        self.visible = False

    def shutter_pose(self, read, pose):
        # The stock shutter reads the main scene camera's world transform
        # before selecting the stereo/mono lens. Its four vectors are packed,
        # not a conventional affine matrix with an unused fourth component.
        source = (C.c_float * 16)()
        if not read(pose, source) or not all(map(isfinite, source)):
            return None
        storage = C.create_string_buffer(79)
        address = (C.addressof(storage) + 15) & ~15
        target = (C.c_float * 16).from_address(address)
        target[:] = source
        for lane in range(4):
            target[12 + lane] += sum(self.origin[i] * source[4*i + lane] for i in range(3))
        return storage, address
