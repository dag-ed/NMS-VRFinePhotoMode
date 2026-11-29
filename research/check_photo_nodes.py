"""Exercise the compiled photo node owner against the stock 7.14 scene routines."""
import argparse
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import tempfile

import pefile

from check_game_paths import Fixture, OBJECT, RETURN, STACK, compose_shutter_offset, load_game_exe


INVALID = 0x7ffff
ROOT = 0x80000
API = OBJECT + 0x1000
MANAGER = OBJECT + 0x10000
REMOVE = 0x187F600
PHOTO_GROUP, PHOTO_CAMERA = 5, 6


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


class SceneTest:
    def __init__(self, game, library):
        self.f = f = Fixture(game)
        base = library.OPTIONAL_HEADER.ImageBase
        for section in library.sections:
            start = base + section.VirtualAddress
            f.prepare(start, section.Misc_VirtualSize)
            f.bytes(start, section.get_data())
        self.exports = {s.name.decode(): base + s.address for s in library.DIRECTORY_ENTRY_EXPORT.symbols}
        for start, end in ((0x1881180, 0x1881255), (0x1883AF0, 0x1883C22),
                           (REMOVE, 0x187F612), (0x191FBC0, 0x191FEEE),
                           (0x1925600, 0x1925A27), (0x19225A0, 0x1922810), (0x200BA0, 0x200BCC)):
            f.original(start, end)
        f.put(API, "QQQ", 0x1881180, 0x1883AF0, REMOVE)
        f.put(0x6EFE830, "Q", MANAGER)
        f.prepare(0x6EFE820, 16)
        self.arrays = {}
        for index, field in enumerate((8, 0x28, 0x70, 0x78, 0x80, 0x90, 0xc0, 0xc8, 0xd8, 0xe0, 0xe8, 0xf0)):
            address = OBJECT + 0x40000 + index * 0x1000
            f.prepare(address, 256)
            f.put(MANAGER + field, "Q", address)
            self.arrays[field] = address
        for i, offset in enumerate((0x100, 0x110, 0x14480)):
            storage = OBJECT + 0x50000 + i * 0x1000
            f.prepare(storage, 256)
            f.put(MANAGER + offset, "IIQ", 16, 0, storage)
        resources, pipeline = OBJECT + 0x60000, OBJECT + 0x61000
        f.put(0x6EFE870, "Q", resources)
        f.put(resources + 0x5c, "I", 1)
        f.put(resources + 0x60, "Q", resources + 0x200)
        f.put(resources + 0x200, "Q", pipeline)
        f.put(pipeline + 8, "I", 8)
        self.allocated = []
        self.released = []
        # Mirror the parent relationships observed in desktop 7.14. The
        # sibling order is synthetic. The lighting camera belongs to root.
        self.make_node(0, 1)
        for slot, parent in ((1, 0), (2, 1), (3, 1), (4, 1), (16, 0)):
            self.make_node(slot, 1)
            self.attach(slot, parent)
        self.stock = {slot: self.node_state(slot) for slot in (0, 1, 2, 3, 4, 16)}
        for slot in (PHOTO_GROUP, PHOTO_CAMERA):
            f.put(self.arrays[0xf0] + slot * 2, "H", 1)
            f.put(self.arrays[0xe8] + slot * 4, "i", -1)
        self.fail_group = False
        self.parent_component = 0

        def group_template():
            self.parent_component = f.reg("R9")
            self.check_name(f.reg("R8"), b"NMSPhotoGroup")

        def camera_template():
            self.parent_component = f.reg("R9")
            self.check_name(f.reg("RDX"), b"NMSPhotoCamera")

        def allocate():
            # Model node allocation and the parent-child link. Removal queue,
            # subtree traversal, handle invalidation and generation bump run stock code.
            kind = f.reg("R8B")
            require(kind in (1, 6), "Unexpected factory type")
            slot = PHOTO_GROUP if kind == 1 else PHOTO_CAMERA
            parent = 0 if kind == 1 else PHOTO_GROUP
            require(f.reg("RCX") == MANAGER and self.parent_component == self.component(parent),
                    "Unexpected registration parent")
            if kind == 1 and self.fail_group:
                f.put(f.reg("RDX"), "I", INVALID)
                return
            require(f.get(self.arrays[0xe8] + slot * 4, "i") == -1, "Slot still active")
            generation = f.get(self.arrays[0xf0] + slot * 2, "H")
            handle = self.make_node(slot, generation)
            self.attach(slot, parent)
            self.allocated.append(handle)
            f.put(f.reg("RDX"), "I", handle)

        def find_int():
            begin, end = f.reg("RCX"), f.reg("RDX")
            found = next((p for p in range(begin, end, 4) if f.get(p, "I") == f.reg("R8D")), end)
            f.reg("RAX", found)

        f.stub(0x18706F0, group_template)
        f.stub(0x1873960, camera_template)
        f.stub(0x191DCD0, allocate)
        f.stub(0x348ED20, find_int)
        f.stub(0x1925A30, lambda: self.released.append(f.reg("EDX")))
        # Template destructors, vector reserve (capacity is preallocated),
        # per-node destructor callbacks are observed at 0x1925A30 above.
        for leaf in (0x1870860, 0x1873AB0, 0x1ECEE0):
            f.stub(leaf)

    def component(self, slot):
        return OBJECT + 0x70000 + slot * 0x100

    def make_node(self, slot, generation):
        handle = generation << 19 | slot
        f = self.f
        for offset in (0xe0, 0xe8):
            f.put(self.arrays[offset] + slot * 4, "I", slot)
        f.put(self.arrays[0xf0] + slot * 2, "H", generation)
        f.put(self.arrays[0x90] + slot * 8, "Q", self.component(slot))
        f.put(self.component(slot) + 8, "I", handle)
        f.put(self.arrays[0x70] + slot * 20, "IIiii", 0, INVALID, -1, -1, -1)
        f.put(self.arrays[0xc0] + slot * 4, "I", 0)
        for field in (0x1c, 0x3c):
            f.put(MANAGER + field, "I", f.get(MANAGER + field, "I") + 1)
        return handle

    def attach(self, slot, parent):
        f, tree = self.f, self.arrays[0x70]
        node, owner = tree + 20 * slot, tree + 20 * parent
        f.put(node + 4, "I", f.get(self.component(parent) + 8, "I"))
        first = f.get(owner + 8, "i")
        if first == -1:
            f.put(owner + 8, "i", slot)
            f.put(node, "I", 0x80000000)
            f.put(node + 12, "ii", slot, slot)
        else:
            last = f.get(tree + 20 * first + 12, "i")
            f.put(node + 12, "ii", last, first)
            f.put(tree + 20 * first + 12, "i", slot)
            f.put(tree + 20 * last + 16, "i", slot)
        f.put(owner, "I", f.get(owner, "I") + 1)
        while parent != INVALID:
            count = self.arrays[0xc0] + parent * 4
            f.put(count, "I", f.get(count, "I") + 1)
            parent = f.get(tree + 20 * parent + 4, "I") & INVALID

    def node_state(self, slot):
        return (bytes(self.f.cpu.mem_read(self.arrays[0x70] + 20 * slot, 20)),
                self.f.get(self.arrays[0xc0] + slot * 4, "I"),
                self.f.get(self.arrays[0xe8] + slot * 4, "I"),
                self.f.get(self.arrays[0xf0] + slot * 2, "H"),
                self.f.get(self.arrays[0x90] + slot * 8, "Q"))

    def check_name(self, ptr, name):
        require(bytes(self.f.cpu.mem_read(ptr, len(name) + 1)) == name + b"\0", "Unexpected node name")

    def call(self, target, *args):
        f = self.f
        f.reg("RSP", STACK)
        for reg, arg in zip(("RCX", "RDX", "R8", "R9"), args):
            f.reg(reg, arg)
        f.run(self.exports[target] if isinstance(target, str) else target, RETURN)
        return f.reg("EAX")

    def flush(self, expected_slots):
        self.released.clear()
        self.call(0x191FDC0, MANAGER)
        require(self.released == expected_slots, f"Unexpected retired slots {self.released}")
        for slot, before in self.stock.items():
            require(self.node_state(slot) == before, f"Unowned node {slot} changed")
        for slot in expected_slots:
            require(self.f.get(self.arrays[0xe8] + slot * 4, "i") == -1, "Retired slot still mapped")


def check(game, library):
    s = SceneTest(game, library)
    pose = json.loads(Path(__file__).with_name("desktop_shutter_714.json").read_text())["pose"]
    original = struct.pack("<16f", *pose)
    shifted = compose_shutter_offset(game, pose)
    source, output, distance = OBJECT + 0x80000, OBJECT + 0x80100, OBJECT + 0x80200
    s.f.bytes(source, original)
    for offset, expected in [(0, original), (-1.6, shifted), (0, original)]:
        s.f.put(distance, "f", offset)
        s.call("translated_photo", source, output, distance)
        require(bytes(s.f.cpu.mem_read(output, 64)) == expected, "Photo differs from stock composition")
        require(bytes(s.f.cpu.mem_read(source, 64)) == original, "Source camera changed")
    print("PASS: compiled shutter translation matches stock composition across all 64 bytes")
    def open_nodes(root=ROOT, pipeline=1):
        return s.call("open_photo", API, root, pipeline) & 0xff
    def close_nodes():
        s.call("close_photo", API)
        require(s.call("photo_group") == INVALID and s.call("photo_camera") == INVALID,
                "Closed camera still accessible to next shutter")
    require(not open_nodes(INVALID) and not open_nodes(pipeline=0), "Accepted missing input")
    s.fail_group = True
    require(not open_nodes(), "Group failure reported success")
    close_nodes()
    s.flush([])
    s.fail_group = False
    require(not open_nodes(pipeline=2), "Unknown pipeline reported success")
    close_nodes()
    s.flush([PHOTO_GROUP])
    old_group = s.allocated[-1]
    for _ in range(20):
        require(open_nodes() and open_nodes(), "Could not open or reuse the camera")
        group, camera = s.call("photo_group"), s.call("photo_camera")
        require(s.allocated[-2:] == [group, camera], "Wrong owned handles")
        require(old_group != group, "Recycled the previous generation")
        s.call(REMOVE, old_group, 0)
        require(s.f.get(MANAGER + 0x14484, "I") == 0, "Stale handle queued a new node")
        require(not open_nodes(ROOT + 1) and not open_nodes(pipeline=2), "Changed live ownership")
        close_nodes()
        close_nodes()
        require(s.f.get(MANAGER + 0x14484, "I") == 1, "Expected one deferred release")
        s.flush([PHOTO_GROUP, PHOTO_CAMERA])
        s.call(REMOVE, group, 0)
        s.flush([])
        old_group = group
    require(len(s.allocated) == 41, "Duplicate or missing allocations")
    print("PASS: group allocation failure, rejected pipeline, 20 open/reuse/close cycles, "
          "subtree retirement, stale handles and stock camera tree")


def build_fixture(directory):
    compiler = shutil.which("cl")
    if compiler is None:
        vswhere = Path(os.environ["ProgramFiles(x86)"]) / "Microsoft Visual Studio/Installer/vswhere.exe"
        paths = subprocess.check_output(
            [vswhere, "-latest", "-products", "*", "-requires", "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
             "-find", r"VC\Tools\MSVC\*\bin\Hostx64\x64\cl.exe", "-utf8"], encoding="utf-8").splitlines()
        if not paths:
            raise RuntimeError("Could not locate the Visual C++ x64 compiler")
        compiler = paths[0]
    source = Path(__file__).resolve().with_name("photo_nodes_fixture.cpp")
    binary = directory / "photo_nodes_fixture.dll"
    subprocess.run([compiler, "/nologo", "/std:c++17", "/O2", "/GS-", "/GR-", "/LD", str(source),
                    "/link", "/MACHINE:X64", "/NODEFAULTLIB", "/NOENTRY", "/OUT:" + str(binary)],
                   cwd=directory, check=True)
    return binary


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("game", type=Path)
    args = parser.parse_args()
    game = load_game_exe(args.game)
    with tempfile.TemporaryDirectory() as temporary:
        with pefile.PE(str(build_fixture(Path(temporary)))) as library:
            check(game, library)
