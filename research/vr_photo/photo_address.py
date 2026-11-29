"""Current-build desktop portal address semantics, reused on the VR shutter."""
import ctypes as C
from functools import lru_cache
from math import isfinite
from pathlib import Path
import struct


ASSETS = Path(__file__).resolve().with_name("assets")
if not ASSETS.is_dir():
    ASSETS = Path(__file__).resolve().parents[2] / "build/vr-address-assets"
RGBA = struct.Struct("<4e")


def current_address(base, read, scene):
    # The desktop RUNES overlay calls these on the game side while preparing the
    # photo. Its compact address contains x, z, y, a flag, system and reality.
    compact = (C.c_uint16 * 6)()
    ptr = C.c_void_p
    C.CFUNCTYPE(ptr, ptr)(base + 0x167D820)(C.byref(compact))
    system = ptr()
    node = C.c_uint32()
    if not (read(scene + 0x72B6B0, system) and system.value and read(scene + 0x72CF60, node)):
        return None
    point = (C.c_float * 4)()
    if node.value >> 19 and node.value & 0x7ffff != 0x7ffff:
        # The stock transform getter uses aligned vector stores.
        storage = C.create_string_buffer(64 + 15)
        matrix = (C.addressof(storage) + 15) & ~15
        C.CFUNCTYPE(None, C.c_uint32, ptr)(base + 0x1883070)(node.value, matrix)
        point[:] = (C.c_float * 4).from_address(matrix + 48)
    else:
        translation = (C.c_float * 8)()
        if not read(scene + 0x72D1C0, translation):
            return None
        point[:] = [translation[i] + translation[i + 4] for i in range(4)]
    if not all(map(isfinite, point)):
        return None
    planet = C.CFUNCTYPE(ptr, ptr, ptr)(base + 0x2C8920)(system, C.byref(point))
    index = C.c_uint16()
    if not planet or not read(planet + 0x50, index):
        return None
    x, z, y, _, system_id, reality = compact
    planet_id = min((index.value + 1) & 0xffff, 15)
    glyphs = f"{planet_id:X}{min(system_id, 4095):03X}{y & 255:02X}{z & 4095:03X}{x & 4095:03X}"
    primary, fallback = C.create_string_buffer(128), C.create_string_buffer(128)
    C.CFUNCTYPE(ptr, C.c_int, C.c_ubyte, ptr, ptr)(base + 0x1385AA0)(
        reality, 1, primary, fallback)
    label = (primary.value or fallback.value).decode("utf-8")
    return (glyphs, label) if label else None


@lru_cache(maxsize=4)
def address_mask(width, height, glyphs, label):
    from PIL import Image, ImageDraw, ImageFilter, ImageFont
    scale = min(width / 1920, height / 1080)
    cell = max(1, round(32 * scale))
    margin = max(1, round(11 * scale))
    font_name = "gamefont.ttf"
    if any('\uac00' <= c <= '\ud7af' for c in label):
        font_name = "koreanfont.ttf"
    elif any(ord(c) >= 0x3000 for c in label):
        font_name = "japanesefont.ttf"
    font = ImageFont.truetype(str(ASSETS / font_name), max(1, round(19 * scale)))
    left, top, right, bottom = font.getbbox(label)
    w = min(width - 2 * margin, max(12 * cell, right - left) + 2)
    h = cell + bottom - top + 3
    if w < 12 * cell or h + margin > height:
        return None
    mask = Image.new("L", (w, h))
    with Image.open(ASSETS / "portals.png") as atlas:
        for i, glyph in enumerate(glyphs):
            x = int(glyph, 16) * 256
            icon = atlas.crop((x, 0, x + 256, 256)).resize((cell, cell), Image.Resampling.LANCZOS)
            mask.paste(icon, (1 + i * cell, 1))
    ImageDraw.Draw(mask).text((1 - left, cell + 2 - top), label, font=font, fill=225)
    edge = mask.filter(ImageFilter.MaxFilter(3))
    return margin, height - margin - h, mask, edge


def stamp(data, width, height, address):
    result = address_mask(width, height, *address)
    if result is None:
        return False
    x, y, mask, edge = result
    coverage, border = mask.tobytes(), edge.tobytes()
    for row in range(mask.height):
        start = row * mask.width
        pixels = (C.c_ubyte * (mask.width * RGBA.size)).from_address(
            data + ((y + row) * width + x) * RGBA.size)
        for col, outer in enumerate(border[start:start + mask.width]):
            if not outer:
                continue
            alpha = coverage[start + col] / 255
            retain = (1 - alpha) * (1 - 0.55 * (outer / 255 - alpha))
            off = col * RGBA.size
            r, g, b, a = RGBA.unpack_from(pixels, off)
            RGBA.pack_into(pixels, off, r * retain + alpha, g * retain + alpha, b * retain + alpha, a)
    return True
