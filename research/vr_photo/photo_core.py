"""Camera settings shared by the launcher, photo mod and legacy SDR export."""
from array import array
from ctypes import c_float
from datetime import datetime
import json
import logging
import math
from pathlib import Path
import struct
import uuid
from xml.etree import ElementTree as ET
import zlib


LAUNCH_RESOLUTION = "NMS_VR_PHOTO_LAUNCH_RESOLUTION"
log = logging.getLogger("NMS.VRPhoto")


def photo_resolution(width, height):
    if (any(type(n) is not int or not 1 <= n <= 8192 for n in (width, height))
            or width * height > 16_777_216):
        raise ValueError("Photo dimensions exceed the 8192-side / 16 megapixel limit")
    return width, height


def desktop_resolution(game_exe):
    graphics = Path(game_exe).parent / "SETTINGS/TKGRAPHICSSETTINGS.MXML"
    root = ET.parse(graphics).getroot()
    dimensions = []
    for name in ("ResolutionWidth", "ResolutionHeight"):
        field, = root.findall(f"./Property[@name='{name}']")
        dimensions.append(int(field.get("value", "")))
    return photo_resolution(*dimensions)


class Settings:
    def __init__(self, path, game_exe=None, *, launch_resolution=None):
        self.path = Path(path)
        data = json.loads(self.path.read_text(encoding="utf-8-sig"))
        self.set_photo_options(data)
        self.width, self.height = photo_resolution(data["width"], data["height"])
        mode = data.get("resolution_mode", "custom")
        if mode not in ("desktop", "custom"):
            raise ValueError("resolution_mode must be 'desktop' or 'custom'")
        self.resolution_source = mode
        if launch_resolution is not None:
            width, height = map(int, launch_resolution.split("x"))
            self.width, self.height = photo_resolution(width, height)
            self.resolution_source = "launcher"
        elif mode == "desktop":
            self.resolution_source = "custom fallback"
            if game_exe is not None:
                try:
                    self.width, self.height = desktop_resolution(game_exe)
                except (OSError, ET.ParseError, ValueError) as exc:
                    log.warning("Desktop photo resolution unavailable, using %dx%d: %s", self.width, self.height, exc)
                else:
                    self.resolution_source = "desktop"
        self.fov = data["vertical_fov"]
        self.lock = data["lock_first_shot"]
        self.enable_photo_shortcut = data.get("enable_photo_shortcut", True)
        self.offset = data["local_offset"]
        if (type(self.lock) is not bool or type(self.enable_photo_shortcut) is not bool
                or type(self.fov) not in (int, float)
                or not 1 <= self.fov <= 150 or not isinstance(self.offset, list) or len(self.offset) != 3
                or any(type(n) not in (int, float) or not -100 <= n <= 100 for n in self.offset)):
            raise ValueError("Invalid camera setting")
        self.output = Path(data["output"]).expanduser()
        if not self.output.is_absolute():
            raise ValueError("PNG output must be an absolute path or start with ~/")

    def set_photo_options(self, data):
        if not isinstance(data, dict):
            raise ValueError("Photo settings must be a JSON object")
        frame = data.get("show_frame", True)
        glyphs = data.get("include_glyphs", True)
        if type(frame) is not bool or type(glyphs) is not bool:
            raise ValueError("show_frame and include_glyphs must be JSON booleans")
        self.show_frame, self.include_glyphs = frame, glyphs

    def reload_photo_options(self):
        self.set_photo_options(json.loads(self.path.read_text(encoding="utf-8-sig")))


class PhotoSession:
    def __init__(self, settings):
        self.settings = settings
        self.ui = 0
        self.locked = None

    def update(self, ui, mode, state, multiplayer):
        current = ui if mode == 5 and state == 2 and not multiplayer else 0
        if current != self.ui:
            self.locked = None
        self.ui = current

    def use_desktop_pause(self, caller, has_peer):
        # The caller has already passed the game's allow-pause and policy checks.
        return bool(self.ui and caller == 0x98C764 and not has_peer)

    def target_size(self, caller):
        if self.ui and caller == 0x98CAC8:
            return self.settings.width, self.settings.height

    def frame(self, request, caller, raw_pose):
        if not self.ui or self.ui != request or caller != 0x99068D:
            return None
        pose = struct.unpack("<16f", raw_pose)
        if not all(map(math.isfinite, pose)):
            return None
        if self.settings.lock:
            if self.locked is None:
                self.locked = pose
            pose = self.locked
        values = list(pose)
        for lane in range(4):
            for axis, amount in enumerate(self.settings.offset):
                delta = c_float(c_float(amount).value * pose[4 * axis + lane]).value
                values[12 + lane] = c_float(values[12 + lane] + delta).value
        return (struct.pack("<16f", *values), self.settings.fov,
                self.settings.width / self.settings.height, 0)


def save_png(settings, rgba16):
    """Pack the stock SDR RGB channels using the same row order and truncation as Steam."""
    w, h = settings.width, settings.height
    if len(rgba16) != w * h * 8:
        raise ValueError("Incomplete RGBA16F readback")
    # A 16-bit lookup avoids unpacking three half-floats per pixel in Python.
    lut = bytearray(65536)
    for bits in range(0x7c00):
        value, = struct.unpack("<e", struct.pack("<H", bits))
        lut[bits] = int(min(1, value) * 255)
    lut[0x7c00] = 255
    def chunk(stream, kind, payload):
        stream.write(struct.pack(">I", len(payload)) + kind + payload
                     + struct.pack(">I", zlib.crc32(kind + payload)))
    settings.output.mkdir(parents=True, exist_ok=True)
    stem = datetime.now().strftime("%Y%m%d-%H%M%S-") + uuid.uuid4().hex[:12]
    out = settings.output / (stem + ".png")
    temp = out.with_suffix(".part")
    stream = temp.open("xb")
    try:
        with stream:
            stream.write(b"\x89PNG\r\n\x1a\n")
            chunk(stream, b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 2, 0, 0, 0))
            compression = zlib.compressobj(3)
            for row in range(h):
                words = array("H", rgba16[row*w*8:(row+1)*w*8])
                rgb = bytearray(w * 3 + 1)
                for channel in range(3):
                    rgb[1+channel::3] = bytes(map(lut.__getitem__, words[channel::4]))
                block = compression.compress(rgb)
                if block:
                    chunk(stream, b"IDAT", block)
            chunk(stream, b"IDAT", compression.flush())
            chunk(stream, b"IEND", b"")
        temp.replace(out)
    finally:
        temp.unlink(missing_ok=True)
    return out
