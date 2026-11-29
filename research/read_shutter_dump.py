"""Extract just the camera inputs from the desktop 7.14 shutter breakpoint dump."""
import argparse
import json
import math
from pathlib import Path, PureWindowsPath
import struct

from check_game_paths import load_game_exe


def extract(data, pe):
    def fields(fmt, offset):
        return struct.unpack_from("<" + fmt, data, offset)

    def word(offset):
        return fields("I", offset)[0]

    if data[:4] != b"MDMP":
        raise ValueError("Expected a Windows minidump.")
    count, offset = fields("II", 8)
    streams = {kind: start for kind, size, start in
               (fields("III", offset + 12 * i) for i in range(count))}
    exception = streams[6]
    if word(exception + 8) != 0x80000003:
        raise ValueError("Unexpected exception code.")
    ip, = fields("Q", exception + 24)
    modules = streams[4]
    for i in range(word(modules)):
        base, size, _, stamp, name = fields("QIIII", modules + 4 + 108 * i)
        path = data[name + 4:name + 4 + word(name)].decode("utf-16le")
        if (PureWindowsPath(path).name.lower() == "nms.exe" and ip - base == 0x990688
                and size == pe.OPTIONAL_HEADER.SizeOfImage and stamp == pe.FILE_HEADER.TimeDateStamp):
            break
    else:
        raise ValueError("Dump is not from the expected 7.14 shutter call.")

    context_size, context = fields("II", exception + 160)
    if context_size < 544 or fields("Q", context + 248)[0] != ip:
        raise ValueError("Unexpected exception context.")
    rsp, = fields("Q", context + 152)
    pose, = fields("Q", context + 192)  # x64 R9
    if pose != rsp + 0x80:
        raise ValueError("Unexpected camera argument.")
    ranges = streams[5]
    for i in range(word(ranges)):
        first, size, location = fields("QII", ranges + 4 + 16 * i)
        if first <= rsp and pose + 64 <= first + size:
            stack = location + rsp - first
            break
    else:
        raise ValueError("Missing shutter stack in the memory list.")
    lens = [fields("f", stack + off)[0] for off in (0x20, 0x28)]
    registers = [fields("f", context + 416 + 16 * i)[0] for i in (6, 7)]
    if lens != registers or data[stack + 0x40] != 0:
        raise ValueError("Expected matching desktop lens arguments.")
    matrix = fields("16f", stack + 0x80)
    if not all(math.isfinite(v) for v in (*matrix, *lens)):
        raise ValueError("Invalid camera values.")
    return {"pose": matrix, "fov_argument": lens[0], "aspect": lens[1]}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("game_exe", type=Path)
    parser.add_argument("dump", type=Path)
    args = parser.parse_args()
    print(json.dumps(extract(args.dump.read_bytes(), load_game_exe(args.game_exe)), indent=2))
