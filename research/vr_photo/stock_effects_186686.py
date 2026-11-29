"""Select the clean branch only across the local stock photo render."""
import ctypes as C
import logging
from math import isfinite
from pathlib import Path
import struct
from threading import Lock, local
from time import monotonic

from pymhf.core import _internal
from pymhf.core._types import FUNCDEF
from pymhf.core.hooking import get_caller, manual_hook

import stock_camera_186686
from photo_body import PhotoBody
import photo_address
from photo_frame import PhotoFrame
from photo_scene import BASE_SIZE, BASE_THUMBNAIL, resource_name
from vr_shutter import B, F, I, P, RENDER, U, valid_node


log = logging.getLogger("NMS.VRPhoto")
STAGES = 0x384
ENABLED = 0x387
VARIABLES = 0x388
INTEGER_VALUE = 0x389
WATER_VARIABLES = (b"WaterRenderer", b"WaterState", b"WaterReflections", b"WaterGodRaysEnabled")
PHOTO_VARIABLES = WATER_VARIABLES + (
    b"RefractionsEnabled", b"LightShaftsEnabled", b"LightShaftsBlurEnabled",
    b"FogQuality", b"CloudQuality",
)
PHOTO_STAGE = b"PhotoCleanCapture"
RGBA16F = struct.Struct("<4e")
SUBMIT = FUNCDEF(C.c_uint64, [P, U, B, B, B, C.c_int64, I])
DISPATCH = FUNCDEF(None, [P])


class PhotoDispatch:
    def __init__(self, camera_field, scene, target, pipeline, index, source_pipeline=None):
        self.camera_field = camera_field
        self.scene = scene
        self.target = target
        self.pipeline = pipeline
        self.source_pipeline = pipeline if source_pipeline is None else source_pipeline
        self.index = index
        self.deadline = monotonic() + 8
        self.ticket = None
        self.texture = None
        self.early = set()
        self.claimed = False
        self.activated = False
        self.other_entries = 0
        self.status = "submission not identified"

    # Submission and execution can arrive on different threads. The caller
    # holds trace_lock while matching tickets in either direction.
    def record_submission(self, ticket):
        if self.claimed:
            return
        if self.ticket is not None or ticket in self.early:
            self.claimed = True
            self.status = "duplicate submission or dispatch already entered"
            return
        self.ticket = ticket
        self.status = "matching dispatch not observed"

    def claim_dispatch(self, ticket, restore_pending):
        if self.claimed:
            return False
        if self.ticket is None:
            if len(self.early) < 64:
                self.early.add(ticket)
            else:
                self.claimed = True
                self.status = "early dispatch history full"
            return False
        if self.ticket != ticket or restore_pending:
            return False
        self.claimed = True
        return True


class StockEffects186686(stock_camera_186686.StockCamera186686):
    __description__ = "Stock VR shutter with photo-only hidden mesh and Combine selection"

    def __init__(self):
        super().__init__()
        base = _internal.BASE_ADDRESS
        self.find_stage = C.CFUNCTYPE(I, P, U, C.c_char_p)(base + 0x1C4090)
        self.find_variable = C.CFUNCTYPE(I, P, U, C.c_char_p)(base + 0x1C4160)
        self.count_stages = C.CFUNCTYPE(I, U, I)(base + 0x187DA90)
        self.get_stage = C.CFUNCTYPE(I, U, I, I, I)(base + 0x187DB00)
        # This variant writes the stage immediately. The adjacent queued setter
        # can leave the old value visible throughout the shutter call.
        self.set_stage = C.CFUNCTYPE(None, U, I, I, I, I)(base + 0x187DBA0)
        self.configure_lens = C.CFUNCTYPE(None, U, F, F, F, F, B, B)(base + 0x1886E80)
        self.calls = local()
        self.trace_lock = Lock()
        self.pending_restore = None
        self.retry_restore = False
        self.dispatch_trace = None
        self.finder = None
        self.in_photo = False
        self.eye_ready = False
        self.photo_scene = U()
        self.base_scene = U()
        self.base_retry = 0
        self.photo_body = None
        self.shortcut = None
        self.shortcut_status = 0
        self.shortcut_retry = 0
        self.photo_addresses = {}
        if stock_camera_186686.RENDERER.sized_scene:
            self.resolve_texture = C.CFUNCTYPE(P, U, I)(base + 0x1881950)
            self.shortcut = C.CDLL(str(Path(__file__).with_name("photo_button.dll")))
            for fn in (self.shortcut.install_photo_button, self.shortcut.take_photo_button):
                fn.argtypes, fn.restype = [], I
            self.open_photo = C.CFUNCTYPE(None, P)(base + 0x991330)
            self.photo_body = PhotoBody(base, self.read_field, self.body_photo_active)
            self.acquire_scene = C.CFUNCTYPE(P, P, I, C.c_char_p, C.c_uint64, P, P)(base + 0x187CBB0)
            self.scene_ready = C.CFUNCTYPE(B, U)(base + 0x187CE70)
            self.camera_in_mode = C.CFUNCTYPE(B, P, I)(base + 0x38C680)

    def body_photo_active(self):
        scene = self.scene.value
        state = I()
        return (scene and self.mode.value == 5
                and self.read_field(scene + self.photo_ui + 0x9A4, state) and state.value in (1, 2))

    def menu_enabled(self, ui):
        # The stock hide-HUD input latches +0x9bd. The shutter can also set
        # +0x9bc to hide controls temporarily without changing this choice.
        hidden = B()
        return bool(self.read_field(ui + 0x9BD, hidden) and hidden.value == 0)

    def shutter_started(self, ui):
        # The stock shutter already owns the output target at ui+0x70.
        # The save callback resolves that same target before its GPU readback.
        if not hasattr(self, "resolve_texture"):
            return
        target = U()
        if not self.read_field(ui + 0x70, target) or not target.value:
            return
        texture = self.resolve_texture(target.value, 0)
        if not texture:
            return
        address = None
        scene = self.scene.value
        if self.settings.include_glyphs and self.menu_enabled(ui) and self.local_photo(scene, (1, 2)):
            try:
                address = photo_address.current_address(_internal.BASE_ADDRESS, self.read_field, scene)
            except (OSError, ValueError):
                log.exception("VR photo address unavailable")
        with self.trace_lock:
            # A cancelled readback may leave an obsolete entry. A new shutter
            # owns its newly allocated target, even if its address was recycled.
            self.photo_addresses.pop(texture, None)
            if address:
                if len(self.photo_addresses) >= 64:
                    self.photo_addresses.pop(next(iter(self.photo_addresses)))
                self.photo_addresses[texture] = address

    @manual_hook("PhotoUiControls186923", offset=0x98CF10, func_def=FUNCDEF(None, [P, F]),
                 detour_time="after")
    def update_controls(self, ui, elapsed):
        if not self.shortcut or self.mode.value != 5:
            return
        scene = self.scene.value
        if not scene or ui != scene + self.photo_ui:
            return
        # Resource creation is asynchronous. Queue it on the game thread once
        # the world UI exists so the very first base photograph can use it.
        if not self.base_scene.value and monotonic() >= self.base_retry:
            self.base_retry = monotonic() + 5
            self.acquire_scene(C.byref(self.base_scene), 8, BASE_THUMBNAIL.encode("ascii"),
                               0, None, C.create_string_buffer(64))
        if self.settings.enable_photo_shortcut and self.shortcut_status == 0 and monotonic() >= self.shortcut_retry:
            self.shortcut_retry = monotonic() + 2
            self.shortcut_status = self.shortcut.install_photo_button()
            if self.shortcut_status:
                log.info("SteamVR photo shortcut installation status=%d", self.shortcut_status)
        pushed = self.shortcut_status == 1 and self.shortcut.take_photo_button()
        if pushed:
            state = I()
            if self.allow.value and self.read_field(ui + 0x9A4, state) and state.value == 0:
                self.open_photo(ui)
                log.info("SteamVR hold requested stock photo mode")
        if self.eye_ready:
            self.finder.set_visible(self.settings, self.menu_enabled(ui))

    def select_scene(self, stock):
        candidate = self.photo_scene.value
        if not candidate:
            return stock
        if candidate != stock and self.scene_ready(candidate):
            # The generated pipeline preserves the stock order and adds one
            # disabled condition at the end. Runtime flags aren't XML defaults.
            if self.count_stages(candidate, STAGES) == self.count_stages(stock, STAGES) + 1:
                return candidate
        log.warning("Sized scene unavailable; using stock VR photo scene")
        return stock

    def copy_scene_state(self, source, destination, *, include_photo_variables=False):
        count = self.count_stages(source, STAGES)
        if count < 0 or self.count_stages(destination, STAGES) != count + 1:
            raise RuntimeError("Unexpected sized scene layout")
        if include_photo_variables:
            self.copy_photo_variables(source, destination)
        for index in range(count):
            enabled = self.get_stage(source, STAGES, index, ENABLED)
            if enabled != self.get_stage(destination, STAGES, index, ENABLED):
                self.set_stage(destination, STAGES, index, ENABLED, enabled)

    def copy_photo_variables(self, source, destination):
        # The count query only accepts stages. Resolve the selected effects on
        # both scenes and copy zero values too when an effect is turned off.
        indices = []
        for name in PHOTO_VARIABLES:
            source_index = self.find_variable(None, source, name)
            destination_index = self.find_variable(None, destination, name)
            if min(source_index, destination_index) < 0:
                raise RuntimeError(f"Missing photo variable {name.decode()} in sized scene")
            indices.append((name.decode(), source_index, destination_index))
        values = {}
        for name, source_index, destination_index in indices:
            value = self.get_stage(source, VARIABLES, source_index, INTEGER_VALUE)
            if value != self.get_stage(destination, VARIABLES, destination_index, INTEGER_VALUE):
                self.set_stage(destination, VARIABLES, destination_index, INTEGER_VALUE, value)
                if value != self.get_stage(destination, VARIABLES, destination_index, INTEGER_VALUE):
                    raise RuntimeError(f"Photo variable {name} copy did not take effect")
            values[name] = value
        log.info("Stock shutter scene variables: %s", values)

    def matches_photo_target(self, scene, target, pipeline):
        handles = (U * 2)()
        return self.read_field(scene + self.photo_ui + 0x70, handles) and tuple(handles) == (target, pipeline)

    def base_thumbnail_draw(self, scene, context, pipeline, target, pose, fov, aspect, mode, option, hmd, last):
        owner = scene + 0x87F9E0 + 0x209B0
        handles = (U * 2)()
        if (pose != owner + 0x10 or mode != 1 or option or self.mode.value != 5
                or not self.read_field(owner, handles) or tuple(handles) != (target, pipeline)):
            return
        texture = self.resolve_texture(target, 0)
        size = (I * 2)()
        if not texture or not self.read_field(texture + 0x10, size) or tuple(size) != BASE_SIZE:
            return
        private = self.base_scene.value
        if not private or private == pipeline or not self.scene_ready(private):
            log.warning("Base thumbnail scene unavailable")
            return
        clean = self.find_stage(None, private, PHOTO_STAGE)
        ui = self.find_stage(None, private, b"UI")
        count = self.count_stages(private, STAGES)
        if not (0 <= clean < count and 0 <= ui < count):
            return
        camera = U()
        clip = (F * 2)()
        if (not self.read_field(context + 8, camera) or not valid_node(camera.value)
                or not self.read_field(context + 0x3C, clip) or not 0 < clip[0] < clip[1]
                or not all(isfinite(v) for v in (clip[1], fov, aspect))):
            return
        # The desktop on-foot selector can use mode 5 (third person) where VR
        # forces mode 4. The base editor and vehicle modes use their own FOV.
        desktop_fov = fov
        manager = scene + 0x92CE30
        if not self.camera_in_mode(manager, 6) and not self.camera_in_mode(manager, 7):
            flag, angle = B(), F()
            if not self.read_field(scene + 0x28335, flag):
                return
            source = None
            if self.camera_in_mode(manager, 5) and not flag.value:
                source = 0x504D300
            elif self.camera_in_mode(manager, 4) and flag.value:
                source = 0x504D2B0
            if source is not None:
                if not self.read_field(_internal.BASE_ADDRESS + source, angle):
                    return
                desktop_fov = angle.value * 0.5
        if not 0 < desktop_fov < 180:
            return
        # Only base photographs use this resource. Its stage choices persist
        # through the queued draw without touching either eye's live pipeline.
        try:
            self.copy_scene_state(pipeline, private)
        except RuntimeError:
            log.exception("Base thumbnail scene layout unavailable")
            return
        self.set_stage(private, STAGES, ui, ENABLED, 0)
        self.set_stage(private, STAGES, clean, ENABLED, 1)
        ratio = size[0] / size[1]
        self.calls.stack[-1] = ((camera.value, fov, aspect, *clip, option, hmd), None, None)
        log.info("Base thumbnail mono: %dx%d FOV %.2f -> %.2f aspect %.6f", *size, fov, desktop_fov, ratio)
        return context, private, target, pose, desktop_fov, ratio, mode, option, 0, last

    def write_photo_stage(self, trace, value):
        self.set_stage(trace.pipeline, STAGES, trace.index, ENABLED, value)
        return self.get_stage(trace.pipeline, STAGES, trace.index, ENABLED) == value

    def restore_photo_stage(self):
        trace = self.pending_restore
        if trace is None:
            return
        try:
            if self.retry_restore and self.find_stage(None, trace.pipeline, PHOTO_STAGE) != trace.index:
                log.error("Cannot retry restoration: original photo stage unavailable")
                return
            if not self.write_photo_stage(trace, 0):
                raise RuntimeError("photo stage still enabled")
        except Exception:
            self.retry_restore = True
            trace.status = "restoration unconfirmed"
            log.exception("Photo dispatch restoration failed")
            return
        trace.status = "restored after verified activation" if trace.activated else "restored after unconfirmed activation"
        self.retry_restore = False
        self.pending_restore = None
        log.info("Photo dispatch finished: %s; other view entries during scope: %d",
                 trace.status, trace.other_entries)

    @get_caller
    @manual_hook("StockPhotoDraw186686", offset=stock_camera_186686.RENDERER.draw, func_def=RENDER)
    def begin_draw(self, context, pipeline, target, pose, fov, aspect, mode, option, hmd, last):
        if not hasattr(self.calls, "stack"):
            self.calls.stack = []
        self.calls.stack.append(None)
        caller = self.begin_draw.caller_address()
        if caller not in (0x991964, 0x988C52) or not hmd or self.pending_restore:
            return
        scene = self.scene.value
        if not scene or context != scene + 0x930DF0:
            return
        if caller == 0x988C52:
            if stock_camera_186686.RENDERER.sized_scene:
                return self.base_thumbnail_draw(scene, context, pipeline, target, pose, fov,
                                                aspect, mode, option, hmd, last)
            return
        if not self.local_photo(scene):
            return
        if not self.matches_photo_target(scene, target, pipeline):
            return
        source_pipeline = pipeline
        pipeline = self.select_scene(source_pipeline)
        index = self.find_stage(None, pipeline, PHOTO_STAGE)
        if not 0 <= index < self.count_stages(pipeline, STAGES):
            log.warning("Photo branch missing; using stock rendering")
            return
        if self.get_stage(pipeline, STAGES, index, ENABLED) != 0:
            log.warning("Unexpected initial photo branch state")
            return
        camera = U()
        clip = (F * 2)()
        if not self.read_field(context + 8, camera) or not valid_node(camera.value):
            return
        if not self.read_field(context + 0x3C, clip) or not (0 < clip[0] < clip[1]):
            return
        if not all(isfinite(v) for v in (clip[1], fov, aspect)) or not pose:
            return
        if self.dispatch_trace is not None and monotonic() < self.dispatch_trace.deadline:
            return
        eye_pose = self.finder.shutter_pose(self.read_field, pose) if self.eye_ready else None
        if eye_pose:
            pose = eye_pose[1]
        self.dispatch_trace = PhotoDispatch(context + 8, scene, target, pipeline, index, source_pipeline)
        self.calls.stack[-1] = ((camera.value, fov, aspect, *clip, option, hmd), eye_pose, self.dispatch_trace)
        if self.shortcut:
            self.dispatch_trace.texture = self.resolve_texture(target, 0)
        ratio = self.settings.width / self.settings.height
        log.info("Stock shutter mono projection: vertical FOV %.2f, aspect %.6f", self.settings.fov, ratio)
        return context, pipeline, target, pose, self.settings.fov, ratio, mode, option, 0, last

    @get_caller
    @manual_hook("StockViewSubmit186686", offset=0x187BB00, func_def=SUBMIT, detour_time="after")
    def view_submitted(self, camera, mode, first, second, third, mask, last, _result_):
        trace = self.dispatch_trace
        if (trace is not None and camera == trace.camera_field
                and self.view_submitted.caller_address() == stock_camera_186686.RENDERER.submit_return
                and getattr(self.calls, "stack", None) and self.calls.stack[-1] is not None
                and self.calls.stack[-1][2] is trace
                and monotonic() < trace.deadline
                and (_result_ & 0x80000000) == 0):
            with self.trace_lock:
                trace.record_submission(_result_)

    @manual_hook("StockViewDispatch186686", offset=0x1904310, func_def=DISPATCH)
    def view_dispatched(self, command):
        owner = self.pending_restore
        if owner is not None and not self.retry_restore:
            owner.other_entries += 1
        frames = getattr(self.calls, "dispatch_frames", None)
        if frames:
            frames.append(None)
            return
        trace = self.dispatch_trace
        if trace is None or trace.claimed or monotonic() >= trace.deadline or not command:
            return
        ticket = C.c_uint64()
        if not self.read_field(command + 8, ticket):
            return
        with self.trace_lock:
            if trace is not self.dispatch_trace or not trace.claim_dispatch(ticket.value, self.pending_restore is not None):
                return
        trace.status = "dispatch skipped: photo state or pipeline changed"
        if (self.scene.value != trace.scene or not self.local_photo(trace.scene)
                or not self.matches_photo_target(trace.scene, trace.target, trace.source_pipeline)
                or self.find_stage(None, trace.pipeline, PHOTO_STAGE) != trace.index
                or self.get_stage(trace.pipeline, STAGES, trace.index, ENABLED) != 0):
            return
        if trace is not self.dispatch_trace or monotonic() >= trace.deadline:
            return
        self.calls.dispatch_frames = [trace]
        self.pending_restore = trace
        try:
            if trace.pipeline != trace.source_pipeline:
                self.copy_scene_state(trace.source_pipeline, trace.pipeline, include_photo_variables=True)
                log.info("Sized photo scene %d selected for %dx%d", trace.pipeline,
                         self.settings.width, self.settings.height)
            trace.activated = self.write_photo_stage(trace, 1)
        except Exception:
            log.exception("Photo dispatch activation failed")
            self.calls.dispatch_frames[-1] = None
            self.restore_photo_stage()
            return
        trace.status = "dispatch active" if trace.activated else "activation unconfirmed"
        log.info("Photo dispatch entered: %s", trace.status)
        if trace.activated:
            self.log_mask_stages(trace.pipeline)

    def log_mask_stages(self, pipeline):
        # Enabled stages indicate possible writers, not executed mesh draws.
        stages = {}
        count = self.count_stages(pipeline, STAGES)
        for name in ("Attributes", "FFXSR2CUSTOM_APPLY", "FlipMask", "Combine"):
            index = self.find_stage(None, pipeline, name.encode("ascii"))
            stages[name] = self.get_stage(pipeline, STAGES, index, ENABLED) if 0 <= index < count else None
        log.info("Photo mask stage enables at dispatch: %s", stages)

    @manual_hook("StockViewDispatch186686", offset=0x1904310, func_def=DISPATCH, detour_time="after")
    def view_dispatch_finished(self, command):
        frames = getattr(self.calls, "dispatch_frames", None)
        if frames and frames.pop() is not None:
            self.restore_photo_stage()

    @manual_hook("StockPhotoDraw186686", offset=stock_camera_186686.RENDERER.draw, func_def=RENDER, detour_time="after")
    def end_draw(self, context, pipeline, target, pose, fov, aspect, mode, option, hmd, last):
        frame = self.calls.stack.pop()
        if frame is not None:
            original_lens, _pose_storage, _trace = frame
            self.configure_lens(*original_lens)
            log.info("Stock shutter reapplied original VR projection")

    def photo_pause_changed(self, active):
        scene = self.scene.value
        ui = scene + self.photo_ui if scene else 0
        editing = bool(self.shortcut and not active and self.local_photo(scene, (1,)))
        if self.photo_body is not None and (active or editing or self.photo_body.enabled):
            try:
                self.photo_body.change(scene, active or editing)
            except Exception:
                log.exception("Could not switch the local photo body")
        self.in_photo = active
        if active or editing:
            if active and stock_camera_186686.RENDERER.sized_scene and not self.photo_scene.value:
                # Hold one resource for the life of this game process. Releasing
                # on photo exit races with outstanding work on the render queue.
                name = resource_name(self.settings.width, self.settings.height).encode("ascii")
                self.acquire_scene(C.byref(self.photo_scene), 8, name, 0, None, C.create_string_buffer(64))
            if self.eye_ready:
                return
            try:
                self.settings.reload_photo_options()
            except (ValueError, OSError) as exc:
                log.warning("Keeping previous photo options: %s", exc)
            try:
                if self.finder is None:
                    self.finder = PhotoFrame()
                eye = self.finder.enter(self.settings, self.menu_enabled(ui) if self.shortcut else True)
                self.eye_ready = True
                log.info("Photo finder eye=%s origin=%s frame=%s glyphs=%s", eye,
                         tuple(self.finder.origin), self.settings.show_frame, self.settings.include_glyphs)
            except (OSError, RuntimeError) as exc:
                log.warning("Photo finder unavailable: %s", exc)
            return
        self.eye_ready = False
        if self.finder is not None:
            try:
                self.finder.leave()
            except RuntimeError as exc:
                log.warning("%s", exc)
        if self.retry_restore:
            self.restore_photo_stage()
        self.dispatch_trace = None

    def read_photo_pixel(self, data, width, x, y):
        pixel = (C.c_ubyte * RGBA16F.size)()
        if self.read_field(data + (y * width + x) * RGBA16F.size, pixel):
            return RGBA16F.unpack(pixel)
        return None

    def observe_photo_pixels(self, texture, data, width, height):
        trace = self.dispatch_trace
        if trace is not None and trace.texture in (None, texture):
            self.dispatch_trace = None
            log.info("Photo dispatch at readback: %s", trace.status)
        with self.trace_lock:
            address = self.photo_addresses.pop(texture, None)
        fmt = B()
        if ((width, height) != (self.settings.width, self.settings.height)
                or not self.read_field(texture + 1, fmt) or fmt.value != 10):
            log.warning("Photo Combine measurement unavailable: unexpected target")
            return
        samples = []
        if address:
            try:
                if photo_address.stamp(data, width, height, address):
                    log.info("VR photo address %s / %s saved in %dx%d readback", *address, width, height)
            except (ImportError, OSError, ValueError):
                log.exception("VR photo address composition unavailable")
        # The stock completion callback returns tightly packed RGBA16F rows.
        # Interior positions avoid the hard mask, which can leave alpha unwritten.
        for x, y in ((1, 2), (2, 2), (3, 2), (2, 1), (2, 3)):
            rgba = self.read_photo_pixel(data, width, width * x // 4, height * y // 4)
            if rgba is None:
                log.warning("Photo Combine measurement unavailable: pixel read failed")
                return
            samples.append(rgba[3])
        signatures = {0.25: "photo fragment", 0.5: "photo compute",
                      0.75: "standard fragment", 0.875: "standard compute"}
        branch = "no consistent signature"
        if len(set(samples)) == 1:
            branch = signatures.get(samples[0], "no recognized signature")
        log.info("Photo Combine readback: %s; interior alpha %s", branch, samples)
        # Rows on both sides permit comparison with the JPEG regardless of row orientation.
        # At 1080p the measured boundary crosses the 32nd row around column 337.
        for y in (height * 32 // 1080, height - 1 - height * 32 // 1080):
            positions = []
            for column in (32, 176, 312, 368, 520, 960):
                x = min(width - 1, width * column // 1920)
                rgba = self.read_photo_pixel(data, width, x, y)
                channels = tuple(round(channel, 4) for channel in rgba) if rgba is not None else None
                positions.append((x, channels))
            log.info("Photo edge readback row %d (x, RGBA): %s", y, positions)
