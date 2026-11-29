"""Run the shipping NMS.py callbacks with stock 7.14 code and a synthetic VR scene."""
import argparse
import ctypes as C
import json
from pathlib import Path
import struct
import sys
import tempfile
from threading import get_native_id
import zlib

from check_game_paths import Fixture, RETURN, check_pause, check_size, check_view, load_game_exe

sys.path.insert(0, str(Path(__file__).resolve().parent / "vr_photo"))
import vr_shutter as vr


class VirtualHeadset:
    def __init__(self, pe, directory):
        # Same pointer layout as the SDK. Game-global and scene memory is private to this test.
        self.image = C.create_string_buffer(0x7000000)
        self.scene = C.create_string_buffer(0x990000)
        self.app = vr.cGcApplication()
        self.peer = C.create_string_buffer(0xa000)
        self.base = base = C.addressof(self.image)
        data = C.addressof(self.scene)
        self.ui = data + vr.PHOTO_UI
        vr.P.from_address(base + 0x6f6c288).value = data
        vr.P.from_address(C.addressof(self.app) + 0x38).value = data
        vr.P.from_address(data + 0x95e848 + 31 * 8).value = C.addressof(self.peer)
        vr.U.from_address(self.ui + 0x70).value = 202
        vr.U.from_address(self.ui + 0x74).value = 101
        vr.U.from_address(base + 0x50f8048).value = 0x80000
        vr.P.from_address(base + 0x6efe870).value = data
        self.pipeline = C.create_string_buffer(0x200)
        resource = C.addressof(self.pipeline)
        vr.U.from_address(resource + 8).value = 8
        C.memmove(resource + 12, vr.DESKTOP_PIPE, len(vr.DESKTOP_PIPE))
        vr.U.from_address(resource + 0x118).value = 47
        vr.B.from_address(resource + 0x138).value = 1
        self.context = C.create_string_buffer(0x48)
        (vr.F * 2).from_address(C.addressof(self.context) + 0x3c)[:] = (.25, 1000)
        self.settings_file = directory / "settings.json"
        config = json.loads((vr.HERE / "photo_settings.json").read_text())
        config.update(width=1537, height=997, vertical_fov=65, local_offset=[-1.6, 0, 0],
                      lock_first_shot=True, output=str(directory / "photos"))
        self.settings_file.write_text(json.dumps(config))
        self.mod = m = vr.VRShutter.__new__(vr.VRShutter)
        m.prepare(base, vr.Settings(self.settings_file))
        self.calls = []
        def group(out, root, name):
            assert (root, name) == (0x80000, b"NMSPhotoGroup")
            C.cast(out, C.POINTER(vr.U))[0] = 0x80004
        def camera(out, parent, name, pipeline):
            assert (parent, name, pipeline) == (0x80004, b"NMSPhotoCamera", 47)
            C.cast(out, C.POINTER(vr.U))[0] = 0x80003
        m.group, m.camera = group, camera
        m.retire = lambda handle, flag: self.calls.append((handle, flag))
        m.find_pipe = lambda *args: resource if args[1:3] == (8, vr.DESKTOP_PIPE) else None
        def pixel_bytes(fmt, w, h, depth):
            f = Fixture(pe)
            f.original(0x2e3e120, 0x2e3e2e0)
            for register, value in zip(("ECX","EDX","R8D","R9D"), (fmt,w,h,depth)):
                f.reg(register, value)
            f.run(0x2e3e120, RETURN)
            return f.reg("EAX")
        m.pixel_bytes = pixel_bytes
        for method in (m.size, m.allocated, m.render, m.pixels, m.pause_policy):
            method.__func__.caller_address = lambda: self.caller

    def update(self, mode=5, state=2, multi=False):
        vr.U.from_address(self.base + 0x6ef0160).value = mode
        vr.U.from_address(self.ui + 0x9a4).value = state
        self.app.mbMultiplayerActive = multi
        self.mod.update(C.pointer(self.app))

    def pause(self, mode, caller, peer):
        self.update(mode)
        self.caller = caller
        vr.B.from_address(C.addressof(self.peer) + 0x9fc0).value = peer
        selected = self.mod.pause_policy(self.base + 0x6ef0150)
        if selected:
            assert vr.U.from_address(selected + 16).value == 0
        assert vr.U.from_address(self.base + 0x6ef0160).value == mode
        return bool(selected)

    def allocate(self, mode, stock):
        self.update(mode)
        self.caller = 0x98cac8
        result = vr.U(202)
        args = C.addressof(result), None, *stock, 0, 10, 0x1140, 2, None
        chosen = self.mod.size(*args)
        self.mod.allocated(*args)
        if chosen:
            assert chosen[:2] == args[:2] and chosen[4:] == args[4:]
        return chosen[2:4] if chosen else stock

    def render_shot(self, source, shot):
        assert self.allocate(5, (960, 1080)) == (1537,997)
        m = self.mod
        m.begin(self.ui)
        source_buf = C.create_string_buffer(source)
        args = C.addressof(self.context), 101, 202, C.addressof(source_buf), 97., 1.6, 1, 0, 1, 0
        self.caller = 0x9879bd
        assert m.render(*args) is None
        self.caller = 0x99068d
        chosen = m.render(*args)
        assert chosen and chosen[2] == 202 and chosen[3] % 16 == 0
        self.context_bytes = C.string_at(chosen[0], 0x48)
        pose = C.string_at(chosen[3], 64)
        assert source_buf.raw[:64] == source
        actual = struct.unpack("<16f", pose)
        expected_x = vr.F(1 + vr.F(-1.6).value).value
        assert (actual[12], actual[13:]) == (expected_x, (2., -4., 1.))
        assert chosen[1] == 47 and chosen[8] == 0
        return pose, (chosen[4], chosen[5], chosen[8]), chosen[1]

    def finish_shot(self, shot):
        self.mod.end(self.ui)
        assert not self.mod.shots and self.calls[-1] == (0x80004, 0)
        self.mod.exporting(self.ui)
        assert self.mod.readbacks[get_native_id()] == (self.ui, 202)
        if shot == 2:
            self.export()
        self.mod.exported(self.ui)
        assert not self.mod.readbacks and not self.mod.pending

    def export(self):
        m = self.mod
        settings = m.session.settings
        w, h = settings.width, settings.height
        tex = C.create_string_buffer(0x20)
        addr = C.addressof(tex)
        vr.B.from_address(addr + 1).value = 10
        (vr.I * 2).from_address(addr + 0x10)[:] = (w,h)
        # Top red, bottom green; last blue pixel checks crop, orientation, RGB order and stride.
        red = struct.pack("<4e",1,0,0,1)
        green = struct.pack("<4e",0,1,0,1)
        blue = struct.pack("<4e",0,0,1,1)
        buf = C.create_string_buffer(red*(w*(h-1)) + green*(w-1) + blue)
        self.caller = 0x9910ee
        m.pixels(addr, C.addressof(buf), 0, 0, 0)
        assert m.writer.acquire(timeout=20)
        m.writer.release()
        out, = settings.output.glob("*.png")
        raw = out.read_bytes()
        assert raw[:8] == b"\x89PNG\r\n\x1a\n"
        offset = 8
        packed = bytearray()
        while offset < len(raw):
            n, tag = struct.unpack_from(">I4s",raw,offset)
            payload = raw[offset+8:offset+8+n]
            assert zlib.crc32(tag + payload) == struct.unpack_from(">I",raw,offset+8+n)[0]
            if tag == b"IHDR":
                assert struct.unpack(">IIBBBBB",payload) == (w,h,8,2,0,0,0)
            if tag == b"IDAT":
                packed.extend(payload)
            offset += 12+n
        assert zlib.decompress(packed) == ((b"\0" + b"\xff\0\0"*w)*(h-1) +
                                            b"\0" + b"\0\xff\0"*(w-1) + b"\0\0\xff")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("game", type=Path)
    pe = load_game_exe(parser.parse_args().game)
    with tempfile.TemporaryDirectory() as tmp:
        device = VirtualHeadset(pe, Path(tmp))
        normal = (0,0,0,1)
        for mode, allow, policy, peer, flags, expected in [
            (5,1,1,0,normal,1), (5,0,1,0,normal,0), (5,1,0,0,normal,0),
            (5,1,1,2,normal,0), (5,1,1,0,(0,1,0,1),0), (5,1,1,0,(0,0,0,0),0),
            (0,1,1,0,normal,1)]:
            check_pause(pe,mode,allow,policy,peer,flags,expected,adapter=device)
        for mode, result in ((0,(1920,1080)),(5,(1537,997))):
            check_size(pe,mode,5,1920,1080,result,adapter=device)
        device.update(5,multi=True)
        assert not device.mod.session.ui and not device.mod.session.target_size(0x98cac8)
        check_view(pe,5,True,adapter=device)
        device.update(5,0)
        assert not device.mod.session.ui and device.mod.session.locked is None
        device.update(5)
        assert device.mod.session.ui and device.mod.session.locked is None
        assert len(device.calls) == 3
        # Missing PC pipeline or failed camera registration must preserve the normal
        # shutter and leave no PNG transaction, camera lock or owned scene group.
        m = device.mod
        source = C.create_string_buffer(struct.pack("<16f",1,0,0,0,0,1,0,0,0,0,1,0,2,1,0,1))
        original_lookup = m.find_pipe
        for camera_fails in (False, True):
            device.allocate(5,(960,1080))
            device.caller = 0x99068d
            m.begin(device.ui)
            if camera_fails:
                m.find_pipe = original_lookup
                m.camera = lambda *args: None
            else:
                m.find_pipe = lambda *args: None
            assert m.render(C.addressof(device.context),101,202,C.addressof(source),97,1.6,1,0,1,0) is None
            m.end(device.ui)
            assert not m.pending and not m.shots and m.session.locked is None
        assert len(device.calls) == 4
    print("PASS: shipped SDK callbacks + stock pause/timestep/exit, target size, 3 mono shutters,"
          " locked camera across head motion, independent scene handles, RGB PNG, re-entry and failure cleanup.")


if __name__ == "__main__":
    main()
