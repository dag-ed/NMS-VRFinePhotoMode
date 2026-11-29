"""No Man's Sky PC/OpenVR photo shutter for Steam build 26540391."""
import ctypes as C
import hashlib
import logging
from pathlib import Path
from threading import Lock, Thread, get_native_id
from xml.etree import ElementTree

from pymhf import Mod
from pymhf.core import _internal
from pymhf.core._types import FUNCDEF
from pymhf.core.hooking import get_caller, manual_hook
from nmspy.data.types import cGcApplication, cGcPhotoModeUI

HERE = Path(__file__).resolve().parent
from photo_core import PhotoSession, Settings, save_png

BUILD = "092236962ee050e419424699b5c343a0173f7773d5ad0866b7ec366d334c07d4"
PHOTO_UI = 0x87F920 + 0x1EF60
DESKTOP_PIPE = b"PIPELINES/PIPELINEDEFERRED.BIN"
# Disable both callbacks on texture creation for the VR save-load comparison.
TEXTURE_HOOKS_ENABLED = False
P, I, U, B, F = C.c_void_p, C.c_int32, C.c_uint32, C.c_uint8, C.c_float
SHUTTER = FUNCDEF(None, [P])
TARGET = FUNCDEF(P, [P, P, I, I, C.c_size_t, B, C.c_size_t, U, P])
RENDER = FUNCDEF(P, [P, U, U, P, F, F, U, B, B, I])
log = logging.getLogger("NMS.VRPhoto")


def valid_node(value):
    return value >> 19 and value & 0x7ffff != 0x7ffff


def bind_photo_camera(mod, base):
    mod.group = C.CFUNCTYPE(P, P, U, C.c_char_p)(base + 0x1881180)
    mod.camera = C.CFUNCTYPE(P, P, U, C.c_char_p, U)(base + 0x1883AF0)
    mod.retire = C.CFUNCTYPE(None, U, B)(base + 0x187F600)
    mod.find_pipe = C.CFUNCTYPE(P, P, I, C.c_char_p, P, C.c_uint64, B, B, B)(base + 0x2DDC4A0)


class VRShutter(Mod):
    __description__ = "Solo VR photo pause, independent mono shutter and local SDR PNG"

    def __init__(self):
        super().__init__()
        game = Path(_internal.BINARY_PATH)
        if game.name.lower() != "nms.exe" or hashlib.sha256(game.read_bytes()).hexdigest() != BUILD:
            raise RuntimeError("This photo mod requires unmodified NMS 7.14 build 26540391")
        xml = ElementTree.parse(game.parent / "SETTINGS/GCUSERSETTINGSDATA.MXML")
        if [p.get("value") for p in xml.findall("./Property[@name='Multiplayer']")] != ["false"]:
            raise RuntimeError("Set NMS Network / Multiplayer to Disabled before loading")
        self.prepare(_internal.BASE_ADDRESS, Settings(HERE / "photo_settings.json"))

    def prepare(self, base, settings):
        self.session = PhotoSession(settings)
        self.base = base
        self.ui_thread = None
        self.shots = {}
        self.targets = {}
        self.pending = set()
        self.readbacks = {}
        self.writer = Lock()
        # Only the 7.14 stock photo pause decision reads this descriptor's mode.
        # All other callers retain the original descriptor and tracking state.
        self.desktop_mode = (U * 5)()
        bind_photo_camera(self, base)
        self.pixel_bytes = C.CFUNCTYPE(U, B, I, I, I)(self.base + 0x2E3E120)
        log.info("VR photo mod ready (texture creation hooks %s)",
                 "enabled" if TEXTURE_HOOKS_ENABLED else "disabled")

    @cGcApplication.Update.before
    def update(self, app):
        data = P.from_address(self.base + 0x6F6C288).value
        address = C.cast(app, P).value
        valid = address and data and P.from_address(address + 0x38).value == data
        ui = data + PHOTO_UI if valid else 0
        previous = self.session.ui
        self.session.update(ui, U.from_address(self.base + 0x6EF0160).value,
                            U.from_address(ui + 0x9a4).value if ui else 0,
                            bool(app.contents.mbMultiplayerActive) if valid else True)
        if previous != self.session.ui:
            self.targets.clear()
            self.pending.clear()
            log.info("VR solo photo mode %s", "entered" if self.session.ui else "exited")
        self.ui_thread = get_native_id()

    @get_caller
    @manual_hook("PhotoModeDescriptor714", offset=0x1CBD00, func_def=FUNCDEF(P, []), detour_time="after")
    def pause_policy(self, _result_):
        if (not self.session.ui or self.pause_policy.caller_address() != 0x98C764
                or self.ui_thread != get_native_id() or _result_ != self.base + 0x6EF0150):
            return
        data = P.from_address(self.base + 0x6F6C288).value
        if not data or self.session.ui != data + PHOTO_UI:
            return
        slots = (P * 32).from_address(data + 0x95e848)
        has_peer = any(slot and B.from_address(slot + 0x9fc0).value >= 2 for slot in slots)
        if self.session.use_desktop_pause(0x98C764, has_peer):
            return C.addressof(self.desktop_mode)

    if TEXTURE_HOOKS_ENABLED:
        @get_caller
        @manual_hook("PhotoTexture714", offset=0x1877620, func_def=TARGET)
        def size(self, out, name, width, height, depth, fmt, flags, kind, descriptor):
            size = self.session.target_size(self.size.caller_address())
            if size and self.ui_thread == get_native_id() and (fmt, flags, kind) == (10, 0x1140, 2):
                return out, name, *size, depth, fmt, flags, kind, descriptor

        @get_caller
        @manual_hook("PhotoTexture714", offset=0x1877620, func_def=TARGET, detour_time="after")
        def allocated(self, out, name, width, height, depth, fmt, flags, kind, descriptor):
            if (self.session.target_size(self.allocated.caller_address()) and out
                    and self.ui_thread == get_native_id() and (fmt, flags, kind) == (10, 0x1140, 2)):
                handle = U.from_address(out).value
                if handle:
                    self.targets[handle] = self.session.ui

    @manual_hook("StockPhotoShutter714", offset=0x9903C0, func_def=SHUTTER)
    def begin(self, request):
        if request and request == self.session.ui:
            target = U.from_address(request + 0x70).value
            if self.targets.pop(target, None) == request:
                self.shots[get_native_id()] = dict(request=request, target=target, group=0)

    def photo_pipeline(self, manager, current):
        descriptor = C.create_string_buffer(0x30)
        resource = self.find_pipe(manager, 8, DESKTOP_PIPE, C.addressof(descriptor), 0, 1, 1, 0)
        if (not resource or U.from_address(resource + 8).value != 8
                or C.string_at(resource + 12, len(DESKTOP_PIPE)+1) != DESKTOP_PIPE + b"\0"
                or not B.from_address(resource + 0x138).value):
            log.warning("Desktop photo pipeline unavailable; keeping stock shutter")
            return
        return U.from_address(resource + 0x118).value

    @get_caller
    @manual_hook("MonoPhotoRender714", offset=0x2DF74F0, func_def=RENDER)
    def render(self, context, pipeline, target, pose, fov, aspect, mode, option, hmd, last):
        shot = self.shots.get(get_native_id())
        if (not shot or self.render.caller_address() != 0x99068D or not hmd or not context or not pose
                or shot["request"] != self.session.ui or shot["group"] or target != shot["target"]
                or pipeline != U.from_address(shot["request"] + 0x74).value):
            return
        manager = P.from_address(self.base + 0x6efe870).value
        root = U.from_address(self.base + 0x50f8048).value
        if not manager or not valid_node(root):
            return
        selected = self.photo_pipeline(manager, pipeline)
        if selected is None:
            return
        group, camera = U(0x7ffff), U(0x7ffff)
        self.group(C.byref(group), root, b"NMSPhotoGroup")
        if not valid_node(group.value):
            return
        shot["group"] = group.value
        self.camera(C.byref(camera), group.value, b"NMSPhotoCamera", selected)
        if not valid_node(camera.value):
            return
        frame = self.session.frame(shot["request"], 0x99068D, C.string_at(pose, 64))
        if frame is None:
            return
        # Private fields consumed by the complete stock render and restore path.
        ctx = C.create_string_buffer(0x48)
        address = C.addressof(ctx)
        U.from_address(address + 8).value = camera.value
        U.from_address(address + 0x14).value = group.value
        C.memmove(address + 0x3c, context + 0x3c, 8)
        tag = getattr(self, "tag_photo_clip", None)
        if tag is not None:
            tag(address)
        matrix = C.create_string_buffer(79)
        aligned = (C.addressof(matrix) + 15) & ~15
        raw, vfov, ratio, mono = frame
        C.memmove(aligned, raw, 64)
        shot.update(storage=(ctx, matrix), rendered=True)
        return address, selected, target, aligned, vfov, ratio, mode, option, mono, last

    @manual_hook("StockPhotoShutter714", offset=0x9903C0, func_def=SHUTTER, detour_time="after")
    def end(self, request):
        shot = self.shots.pop(get_native_id(), None)
        if shot:
            if shot["group"]:
                self.retire(shot["group"], 0)
            if shot.get("rendered") and request == self.session.ui:
                self.pending.add((request, shot["target"]))

    @cGcPhotoModeUI.OnRenderScreenshotFinished.before
    def exporting(self, request):
        if request and request == self.session.ui:
            key = request, U.from_address(request + 0x70).value
            if key in self.pending:
                self.pending.remove(key)
                self.readbacks[get_native_id()] = key

    @get_caller
    @manual_hook("PhotoReadback714", offset=0x2E46BC0, func_def=FUNCDEF(P, [P, P, I, I, I]),
                 detour_time="after")
    def pixels(self, texture, data, level, layer, flag):
        thread = get_native_id()
        if (thread not in self.readbacks or self.pixels.caller_address() != 0x9910EE
                or not texture or not data or level or layer or flag):
            return
        self.readbacks.pop(thread)
        settings = self.session.settings
        w, h = (I * 2).from_address(texture + 0x10)
        fmt = B.from_address(texture + 1).value
        if ((w, h) != (settings.width, settings.height) or fmt != 10
                or self.pixel_bytes(fmt, w, h, 1) != w*h*8 or B.from_address(self.base + 0x62bd527).value):
            log.warning("Skipping PNG: unexpected photo dimensions, format or HDR")
            return
        if not self.writer.acquire(blocking=False):
            log.warning("Previous PNG is being saved; stock shutter still available")
            return
        try:
            raw = C.string_at(data, w*h*8)
            def write():
                try:
                    log.info("Saved %s", save_png(settings, raw))
                except Exception:
                    log.exception("Could not save photo PNG")
                finally:
                    self.writer.release()
            Thread(target=write, name="NMS photo PNG", daemon=True).start()
        except BaseException:
            self.writer.release()
            raise

    @cGcPhotoModeUI.OnRenderScreenshotFinished.after
    def exported(self, request):
        self.readbacks.pop(get_native_id(), None)
