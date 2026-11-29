"""Use the local player's external model during the stock VR photo session."""
import ctypes as C
import logging

from cyminhook import MinHook


log = logging.getLogger("NMS.VRPhoto")
PLAYER = 0x72CE80
MODEL = 0x148
SELECT_MODEL = 0x15516A0
UPDATE_MODEL = 0x1551A30
MODEL_MODE = 0x158
EXTERNAL_MODEL = 4


class PhotoBody:
    def __init__(self, base, read, in_photo):
        self.read = read
        self.in_photo = in_photo
        self.base = base
        self.refresh = C.CFUNCTYPE(None, C.c_void_p)(base + UPDATE_MODEL)
        self.hook = None
        self.enabled = False
        self.owner = None

    def local_model(self, scene):
        model = C.c_void_p()
        player = C.c_void_p()
        if scene and self.read(scene + PLAYER + MODEL, model) and model.value:
            if self.read(model.value, player) and player.value == scene + PLAYER:
                return model.value
        return None

    def select(self, model):
        mode = self.hook.original(model)
        # Preserve the game's hidden, vehicle and special states. Only the
        # on-foot camera alternatives share the external photo representation.
        if mode in (2, 3) and model == self.owner and self.in_photo():
            return EXTERNAL_MODEL
        return mode

    def change(self, scene, active):
        model = self.local_model(scene)
        if active and model and self.owner == model and self.enabled:
            return
        previous, self.owner = self.owner, None
        if self.enabled:
            self.hook.disable()
            self.enabled = False
        if active and model:
            if self.hook is None:
                self.hook = MinHook(signature=C.CFUNCTYPE(C.c_int, C.c_void_p),
                                    target=self.base + SELECT_MODEL, detour=self.select)
            self.hook.enable()
            self.enabled = True
            self.owner = model
        if model and (self.owner or previous == model):
            # The simulation can already be paused. Apply the game's own mesh
            # update immediately on the same thread as the photo UI transition.
            self.refresh(model)
            mode = C.c_int()
            if self.read(model + MODEL_MODE, mode):
                log.info("Photo body %s: applied model mode=%d", "enter" if active else "exit", mode.value)
