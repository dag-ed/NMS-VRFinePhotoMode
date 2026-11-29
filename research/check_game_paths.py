"""Exercise the 7.14 photo control flow entirely inside an x86-64 emulator.

Only the listed code/data ranges come from the local NMS.exe. Objects, device
properties and leaf calls are test fixtures. This does not launch or attach to NMS.
"""
import argparse
import hashlib
import json
import math
import struct
from pathlib import Path

import pefile
from unicorn import Uc, UC_ARCH_X86, UC_MODE_64, UC_HOOK_CODE
from unicorn import x86_const as x


EXPECTED = "092236962ee050e419424699b5c343a0173f7773d5ad0866b7ec366d334c07d4"
STACK = 0x20000008
APP = 0x30000000
OBJECT = 0x40000000
RETURN = 0x50000000
PAUSE = 0x6F77B25


class Fixture:
    def __init__(self, pe):
        self.pe = pe
        self.cpu = Uc(UC_ARCH_X86, UC_MODE_64)
        self.pages = set()
        self.prepare(STACK - 0x1000, 0x2000)
        self.put(STACK, "Q", RETURN)
        self.put(RETURN, "B", 0x90)
        self.reg("RSP", STACK)

    def prepare(self, address, size):
        for page in range(address & ~4095, address + size, 4096):
            if page not in self.pages:
                self.cpu.mem_map(page, 4096)
                self.pages.add(page)

    def bytes(self, address, data):
        self.prepare(address, len(data))
        self.cpu.mem_write(address, data)

    def put(self, address, fmt, *values):
        self.bytes(address, struct.pack("<" + fmt, *values))

    def get(self, address, fmt):
        return struct.unpack("<" + fmt, self.cpu.mem_read(address, struct.calcsize("<" + fmt)))[0]

    def original(self, start, end):
        # Execute at RVAs, preserving the original RIP-relative distances.
        self.bytes(start, self.pe.get_data(start, end - start))

    def reg(self, name, value=None):
        register = getattr(x, "UC_X86_REG_" + name)
        if value is None:
            return self.cpu.reg_read(register)
        self.cpu.reg_write(register, value)

    def stub(self, address, action=None):
        self.put(address, "B", 0xC3)
        if action is not None:
            self.cpu.hook_add(UC_HOOK_CODE, lambda *_: action(), begin=address, end=address)

    def run(self, start, end):
        self.cpu.emu_start(start, end, count=2000)
        if self.reg("RIP") != end:
            raise RuntimeError(f"Did not reach expected endpoint {end:x}")


def check_pause(pe, mode, allow, predicate, slot_state, initial, expected, *, solo_vr_trial=False, adapter=None):
    f = Fixture(pe)
    f.original(0x98C6D4, 0x98C79C)
    f.original(0x98D7D1, 0x98D7FC)
    f.original(0x2DD820, 0x2DD85D)
    f.put(0x6F6C288, "Q", APP)
    f.put(APP + 0x969270, "Q", OBJECT)
    f.put(OBJECT, "Q", OBJECT + 0x1000)
    f.put(OBJECT + 0x1030, "Q", OBJECT + 0x2000)
    f.stub(OBJECT + 0x2000, lambda: f.reg("RAX", predicate))
    def mode_descriptor():
        caller = f.get(f.reg("RSP"), "Q")
        if adapter and adapter.pause(mode, caller, slot_state):
            f.put(OBJECT + 0x5010, "I", 0)
            f.reg("RAX", OBJECT + 0x5000)
        else:
            f.reg("RAX", 0x6EF0150)
    f.stub(0x1CBD00, mode_descriptor)
    f.put(0x6EF0160, "I", mode)
    f.put(0x534C48B, "B", allow)
    f.prepare(APP + 0x95E848, 32 * 8)
    # Exercise the last slot as well as an empty list.
    f.put(APP + 0x95E848 + 31 * 8, "Q", OBJECT + 0x3000 if slot_state else 0)
    f.put(OBJECT + 0x3000 + 0x9FC0, "B", slot_state)
    before, sibling, override, gate = initial
    f.put(PAUSE, "BB", before, sibling)
    f.put(0x6F77B28, "B", override)
    f.put(0x6F77B2A, "B", gate)
    f.reg("RSI", 1)
    f.reg("R13", 0)
    if solo_vr_trial and mode == 5 and slot_state < 2:
        # Model confirmed solo only inside this fixture. Enter the same remaining
        # guards as desktop when, and only when, stock code reaches its VR test.
        f.cpu.hook_add(UC_HOOK_CODE, lambda *_: f.reg("RIP", 0x98C76A),
                       begin=0x98C768, end=0x98C768)
    f.run(0x98C6D4, 0x98C79C)
    actual = f.get(PAUSE, "B")
    if actual != expected:
        raise RuntimeError(f"Unexpected pause request {actual}, expected {expected}")
    # The stock update path selects either the supplied timestep or zero.
    timestep = 0x3C888889
    f.reg("XMM1", timestep)
    f.run(0x2DD820, 0x2DD85D)
    zero_dt = not override and (expected or sibling or not gate)
    if f.reg("XMM1") != (0 if zero_dt else timestep):
        raise RuntimeError("Timestep mismatch")
    f.reg("R13", 0)
    f.run(0x98D7D1, 0x98D7FC)
    if (f.get(PAUSE, "B"), f.get(PAUSE + 1, "B")) != (expected if override else 0, sibling):
        raise RuntimeError("Unexpected exit or sibling flag")
    if solo_vr_trial or adapter:
        f.reg("XMM1", timestep)
        f.run(0x2DD820, 0x2DD85D)
        after_exit = f.get(PAUSE, "B")
        still_paused = not override and (after_exit or sibling or not gate)
        if f.reg("XMM1") != (0 if still_paused else timestep):
            raise RuntimeError("Unexpected timestep after photo exit")


def check_size(pe, mode, setting, width, height, expected, adapter=None):
    f = Fixture(pe)
    f.original(0x98CA02, 0x98CAC3)
    f.original(0x4BF6F90, 0x4BF6F94)
    f.stub(0x1CBD00, lambda: f.reg("RAX", OBJECT))
    f.stub(0x1CBDD0, lambda: f.reg("RAX", OBJECT + 0x1000))
    values = {2: width, 3: height, 0x22: setting}
    f.stub(0x2C514D0, lambda: f.reg("RAX", values[f.reg("EDX")]))
    f.put(OBJECT + 0x10, "I", mode)
    f.put(OBJECT + 0x18, "ff", float(width), float(height))
    f.run(0x98CA02, 0x98CAC3)
    size = (f.reg("R8D"), f.reg("R9D"))
    if adapter:
        size = adapter.allocate(mode, size)
    if size != expected:
        raise RuntimeError("Unexpected dimensions at target creation")


def check_stock_lens(pe, mode, width, height, expected_fov, expected_aspect):
    """Follow the actual photo callback's lens selection before render dispatch."""
    f = Fixture(pe)
    f.original(0x9903C0, 0x99047C)
    for constant in (0x4BF75F4, 0x4BF74E0, 0x4BF6F90):
        f.original(constant, constant + 4)
    display, vtable, get_size = OBJECT + 0x1000, OBJECT + 0x2000, OBJECT + 0x3000
    f.put(display, "Q", vtable)
    f.put(vtable + 0x58, "Q", get_size)
    f.stub(get_size, lambda: f.put(f.reg("RDX"), "ii", width, height))
    f.stub(0x1D12A0, lambda: f.reg("RAX", display))
    f.stub(0x1CBD00, lambda: f.reg("RAX", OBJECT))
    f.put(OBJECT + 0x10, "I", mode)
    f.put(OBJECT + 0x200, "f", 97)
    f.put(0x6F6C288, "Q", APP)
    f.put(0x6F6E40C, "f", 80)
    f.put(APP + 0x26494, "f", 1.5)
    f.run(0x9903C0, 0x99047C)
    for register, expected in [("XMM6", expected_fov), ("XMM7", expected_aspect)]:
        bits = f.reg(register) & 0xffffffff
        value = struct.unpack("<f", struct.pack("<I", bits))[0]
        if not math.isclose(value, expected, rel_tol=1e-6):
            raise RuntimeError(f"Unexpected stock lens {register}: {value}")


def check_mono_frustum(pe, width, height):
    """Execute the stock mono near-plane calculation with a full-frame viewport."""
    f = Fixture(pe)
    f.original(0x2E0B820, 0x2E0B916)
    for constant in (0x4BF6F90, 0x4BF52C8, 0x4BF74E0, 0x4C01340, 0x4C00620):
        f.original(constant, constant + 16)
    def float_bits(value):
        return struct.unpack("<I", struct.pack("<f", value))[0]
    def tanf():
        radians = struct.unpack("<f", struct.pack("<I", f.reg("XMM0") & 0xffffffff))[0]
        f.reg("XMM0", float_bits(math.tan(radians)))
    f.stub(0x3491E30, tanf)  # CRT tanf is imported by this build.
    f.prepare(OBJECT, 24)
    f.reg("RCX", OBJECT)
    f.reg("XMM1", float_bits(60.0))
    f.reg("XMM2", float_bits(width / height))
    f.reg("XMM3", float_bits(0.25))
    f.put(STACK + 0x28, "f", 1000.0)
    f.put(STACK + 0x30, "Q", 0x4C00620)
    f.run(0x2E0B820, RETURN)
    vertical = 0.25 * math.tan(math.radians(30))
    horizontal = vertical * width / height
    expected = (-horizontal, horizontal, -vertical, vertical, 0.25, 1000.0)
    actual = struct.unpack("<6f", f.cpu.mem_read(OBJECT, 24))
    if not all(math.isclose(v, e, rel_tol=1e-6) for v, e in zip(actual, expected)):
        raise RuntimeError(f"Incorrect mono frustum for {width}x{height}: {actual}")
    return actual


def compose_shutter_offset(pe, pose):
    """Run stock child-to-parent composition on the measured desktop pose."""
    f = Fixture(pe)
    f.original(0x1925F30, 0x1926147)
    manager, parent, child = OBJECT, 1, 2
    local, world, flags, links, indices = [manager + i * 0x1000 for i in range(1, 6)]
    for offset, address in ((0x48, local), (0x60, world), (0x78, flags),
                            (0x70, links), (0xe8, indices)):
        f.put(manager + offset, "Q", address)
        f.prepare(address, 0x200)
    f.put(indices + 4 * parent, "i", parent)
    f.put(links + 20 * child + 4, "I", 0x80000 + parent)
    f.put(flags + child, "B", 0x20)
    f.put(world + 64 * parent, "16f", *pose)
    f.put(local + 64 * child, "16f", 1,0,0,0, 0,1,0,0, 0,0,1,0, -1.6,0,0,1)
    f.reg("RCX", manager)
    f.reg("EDX", child)
    f.run(0x1925F30, RETURN)
    moved = bytes(f.cpu.mem_read(world + 64 * child, 64))
    floats = struct.unpack("<16f", moved)
    # The engine applies the local X displacement across all four packed lanes.
    # Reproduce the two single-precision operations independently.
    def f32(value):
        return struct.unpack("<f", struct.pack("<f", value))[0]
    expected = tuple(f32(origin + f32(f32(-1.6) * right))
                     for origin, right in zip(pose[12:], pose[:4]))
    if floats[:12] != tuple(pose[:12]) or floats[12:] != expected:
        raise RuntimeError("Unexpected stock camera translation.")
    return moved


def check_view(pe, mode, dedicated, measured=None, adapter=None):
    """Run the whole shutter callback on fixture objects, including its nested render call.

    The trial changes arguments only inside Unicorn. The two contexts, the
    renderer and the projection sink stand in for objects owned by a live game.
    """
    f = Fixture(pe)
    f.original(0x9903C0, 0x990772)
    f.original(0x2DF74F0, 0x2DF7798)
    for start in (0x72EE9B0, 0x72EE630, 0x72EE940, 0x72EE780):
        f.prepare(start, 16)  # Runtime constants. Saved matrices overwrite these initial values.
    f.original(0x4BFFF40, 0x4BFFF50)
    for constant in (0x4BF75F4, 0x4BF74E0, 0x4BF6F90, 0x4B0BF6C):
        f.original(constant, constant + 4)
    live, photo = APP + 0x930D10, OBJECT + 0x8000
    request, display, vtable = OBJECT + 0x1000, OBJECT + 0x2000, OBJECT + 0x3000
    live_handle, photo_handle = 0x80001, 0x80003
    f.put(0x6F6C288, "Q", APP)
    f.put(0x6F6E40C, "f", measured["fov_argument"] * 2 if measured else 80)
    f.put(APP + 0x26494, "f", 1 if measured else 1.5)
    f.put(OBJECT + 0x10, "I", mode)
    f.put(OBJECT + 0x200, "f", 97)
    f.put(display, "Q", vtable)
    f.put(vtable + 0x58, "Q", OBJECT + 0x4000)
    f.stub(OBJECT + 0x4000, lambda: f.put(f.reg("RDX"), "ii", 2560, 1440))
    f.stub(0x1D12A0, lambda: f.reg("RAX", display))
    f.stub(0x1CBD00, lambda: f.reg("RAX", OBJECT))
    f.stub(0x1CBDD0, lambda: f.reg("RAX", OBJECT))
    settings = {2: 2560, 3: 1440, 0x22: 0, 0x1d: 0}
    f.stub(0x2C514D0, lambda: f.reg("EAX", settings[f.reg("EDX")]))
    f.put(request + 0x70, "II", 202, 101)
    for context, handle in ((live, live_handle), (photo, photo_handle)):
        f.put(context + 8, "I", handle)
        f.put(context + 0x14, "I", handle + 1)
        f.put(context + 0x3c, "ff", 0.25, 1000)

    # Use distinct transform arrays, as do the stock shutter getter (+0x60)
    # and the getter used for save/restore inside the renderer (+0x48).
    manager = OBJECT + 0x10000
    f.put(0x6EFE830, "Q", manager)
    arrays = {}
    for index, offset in enumerate((0x48, 0x50, 0x60, 0x78, 0x90, 0xa0, 0xd0, 0xe8, 0xf0), 1):
        arrays[offset] = manager + index * 0x1000
        f.prepare(arrays[offset], 0x200)
        f.put(manager + offset, "Q", arrays[offset])
    f.put(manager + 0x240, "I", 42)
    for slot in range(1, 5):
        component = OBJECT + 0x20000 + slot * 0x100
        f.put(arrays[0xe8] + 4 * slot, "i", slot)
        f.put(arrays[0xf0] + 2 * slot, "h", 1)
        f.put(arrays[0x90] + 8 * slot, "Q", component)
        f.put(component + 8, "I", 0x80000 + slot)
    for start, end in ((0x187FE20, 0x187FED1), (0x1889560, 0x18895DD),
                       (0x18804C0, 0x188052A), (0x191A600, 0x191A6DF),
                       (0x1924E90, 0x1924F6C)):
        f.original(start, end)

    def matrix(x_pos, turned=False):
        right, forward = ((0, 0, -1), (1, 0, 0)) if turned else ((1, 0, 0), (0, 0, 1))
        return struct.pack("<16f", *right, 0, 0, 1, 0, 0, *forward, 0, x_pos, 2, -4, 1)

    def transform(offset, handle):
        return arrays[offset] + 64 * (handle & 0x7ffff)

    def stored(handle):
        return bytes(f.cpu.mem_read(transform(0x48, handle), 64))

    saved_photo = matrix(-7)
    f.bytes(transform(0x48, photo_handle), saved_photo)
    resources = {live_handle: {600: 11, 601: 22}, photo_handle: {600: 33, 601: 44}}
    lenses = {live_handle: None, photo_handle: None}
    draws, gates = [], []
    def draw():
        handle = f.get(f.reg("RCX"), "I")
        draws.append((handle, stored(handle), resources[handle].copy(), lenses[handle],
                      stored(live_handle), resources[live_handle].copy(), lenses[live_handle]))

    def projection():
        floats = struct.unpack("<ff", struct.pack("<II", f.reg("XMM1") & 0xffffffff,
                                                  f.reg("XMM2") & 0xffffffff))
        lenses[f.reg("ECX")] = (*floats, f.get(f.reg("RSP") + 0x38, "B"))

    f.stub(0x1878C90, lambda: gates.append(f.reg("CL")))
    f.stub(0x1880120, lambda: f.reg("EAX", resources[f.reg("ECX")][f.reg("EDX")]))
    f.stub(0x1880190, lambda: resources[f.reg("ECX")].update({f.reg("EDX"): f.reg("R8D")}))
    f.stub(0x18788B0, draw)
    f.stub(0x1883C30, projection)
    aux_calls = []
    f.stub(0x2C52C60, lambda: aux_calls.append(f.reg("ECX")))
    for leaf in (0x19264F0, 0x2DDF680, 0x1B1600, 0x2DDB9E0):
        f.stub(leaf)

    # Run three shutters on the same fixture. Move only the live camera for
    # the second shot and only the locked photo camera for the third.
    active = photo_handle if dedicated else live_handle
    if measured:
        base_pose = struct.pack("<16f", *measured["pose"])
        moved_pose = compose_shutter_offset(pe, measured["pose"])
    for shot, (live_x, photo_x) in enumerate(((1, 3), (9, 3), (9, -3))):
        source, original, locked = matrix(live_x), matrix(live_x + 1), matrix(photo_x, True)
        if measured:
            source = original = base_pose
        f.bytes(transform(0x60, live_handle), source)
        f.bytes(transform(0x48, live_handle), original)
        # Exercise the zero, old, and current stamp branches of the stock
        # transform writer. Keep a distinguishable prior matrix for each shot.
        stamp = (0, 41, 42)[shot]
        history = transform(0x50, live_handle)
        stamp_address = arrays[0xd0] + 4 * (live_handle & 0x7ffff)
        previous = matrix(-10 - shot)
        f.bytes(history, previous)
        f.put(stamp_address, "I", stamp)
        f.reg("RSP", STACK)
        f.reg("RCX", request)
        f.run(0x9903C0, 0x990688)
        pose_arg = f.reg("R9")
        if f.reg("RCX") != live or bytes(f.cpu.mem_read(pose_arg, 64)) != source:
            raise RuntimeError("Stock shutter did not read the expected live transform")
        render_pose = source
        if measured and shot == 1:
            render_pose = moved_pose
            f.bytes(pose_arg, render_pose)
        selected_pipeline = 101
        if adapter:
            render_pose, lens, selected_pipeline = adapter.render_shot(source, shot)
            # The game code below reads the exact private context fields produced by the mod.
            f.bytes(photo, adapter.context_bytes)
            f.reg("RCX", photo)
            f.reg("EDX", selected_pipeline)
            f.bytes(pose_arg, render_pose)
            f.put(f.reg("RSP") + 0x20, "f", lens[0])
            f.put(f.reg("RSP") + 0x28, "f", lens[1])
            f.put(f.reg("RSP") + 0x40, "B", lens[2])
        elif dedicated:
            render_pose = locked
            f.reg("RCX", photo)
            f.bytes(pose_arg, locked)
            f.put(f.reg("RSP") + 0x20, "f", 65)
            f.put(f.reg("RSP") + 0x28, "f", 1537 / 997)
            f.put(f.reg("RSP") + 0x40, "B", 0)
        f.run(0x990688, RETURN)
        if len(draws) != shot + 1 or gates != [0, 1] * (shot + 1):
            raise RuntimeError("Expected a single draw within each stock shutter")
        if aux_calls != [active + 1, active + 1] * (shot + 1):
            raise RuntimeError("Shutter used an unexpected auxiliary object")
        handle, pose, bindings, lens, live_pose, live_bindings, live_lens = draws[-1]
        if (handle, pose, bindings) != (active, render_pose, {600: selected_pipeline, 601: 202}):
            raise RuntimeError("Unexpected pose or resources at draw")
        expected_lens = (65, 1537 / 997, 0) if dedicated else (
            (97, 1.6, 1) if mode == 5 else (60, 2560 / 1440, 0))
        if measured:
            expected_lens = (measured["fov_argument"], measured["aspect"], 0)
        if adapter:
            expected_lens = (65, 1537 / 997, 0)
            adapter.finish_shot(shot)
        if not all(math.isclose(a, b, rel_tol=1e-6) for a, b in zip(lens, expected_lens)):
            raise RuntimeError("Unexpected shutter projection")
        if dedicated and (live_pose, live_bindings, live_lens) != (original, {600: 11, 601: 22}, None):
            raise RuntimeError("Photo draw changed the live camera")
        if stored(live_handle) != original or stored(photo_handle) != saved_photo:
            raise RuntimeError("Transform was not restored")
        expected_history = previous if dedicated else (render_pose, original, previous)[shot]
        if bytes(f.cpu.mem_read(history, 64)) != expected_history:
            raise RuntimeError("Unexpected contents in the live camera's second transform array")
        if f.get(stamp_address, "I") != (stamp if dedicated else 42):
            raise RuntimeError("Unexpected live transform stamp after shutter")
        if resources != {live_handle: {600: 11, 601: 22}, photo_handle: {600: 33, 601: 44}}:
            raise RuntimeError("Render bindings were not restored")


def check_camera_registration(pe, parent, resource_type, accepted):
    """Exercise the named camera factory's guards. Node allocation is a stub."""
    f = Fixture(pe)
    f.original(0x1883AF0, 0x1883C22)
    destination, name = OBJECT + 0x1000, OBJECT + 0x2000
    nodes, component, pipeline = OBJECT + 0x3000, OBJECT + 0x4000, OBJECT + 0x5000
    resources = OBJECT + 0x6000
    f.put(0x6EFE830, "Q", nodes)
    f.put(nodes + 0xe8, "Q", nodes + 0x200)
    f.put(nodes + 0x204, "i", 1)
    f.put(nodes + 0x90, "Q", nodes + 0x300)
    f.put(nodes + 0x308, "Q", component)
    f.put(component + 8, "I", 0x80001)
    f.put(0x6EFE870, "Q", resources)
    f.put(resources + 0x5c, "I", 1)
    f.put(resources + 0x60, "Q", resources + 0x200)
    f.put(resources + 0x200, "Q", pipeline)
    f.put(pipeline + 8, "I", resource_type)
    f.bytes(name, b"PhotoCamera\0")
    f.put(destination, "I", 0)
    f.reg("RCX", destination)
    f.reg("EDX", parent)
    f.reg("R8", name)
    f.reg("R9D", 1)
    calls = []
    def initialize():
        if (f.reg("RDX"), f.reg("R8"), f.reg("R9")) != (name, pipeline, component):
            raise RuntimeError("Named camera initialization arguments differ")
        calls.append("init")
    def allocate():
        if (f.reg("RCX"), f.reg("RDX"), f.reg("R8B")) != (nodes, destination, 6):
            raise RuntimeError("Unexpected registration arguments")
        f.put(destination, "I", 0x80003)
        calls.append("register")
    f.stub(0x1873960, initialize)
    f.stub(0x191DCD0, allocate)
    f.stub(0x1873AB0, lambda: calls.append("cleanup"))
    f.run(0x1883AF0, RETURN)
    if calls != (["init", "register", "cleanup"] if accepted else []):
        raise RuntimeError("Unexpected camera registration path")
    if f.reg("RAX") != destination or f.get(destination, "I") != (0x80003 if accepted else 0x7ffff):
        raise RuntimeError("Unexpected camera registration result")


def check_static_links(pe):
    # Follow rel32 call sites on disk. Where MSVC emits split function ranges,
    # consult chained x64 unwind records to confirm the containing function.
    for caller, callee in [
        (0x63A059, 0x1CBD00), (0x63A061, 0x2CB51E0), (0x99064A, 0x187FE20),
        (0x990688, 0x2DF74F0), (0x9879B8, 0x2DF74F0), (0x1878B7C, 0x190B300),
        (0x190BA1C, 0x190C430), (0x190DEE4, 0x18FD600), (0x99102B, 0x187E700),
        (0x2DF75F7, 0x1883C30), (0x1883CFA, 0x18EB910), (0x18EBAB5, 0x2E0B820),
        (0x2DFB62E, 0x1881180), (0x2DFB64B, 0x1883AF0), (0x2DFB670, 0x1883AF0),
        (0x2DFB690, 0x1883AF0), (0x2DF55C7, 0x1883AF0),
    ]:
        opcode, relative = struct.unpack("<Bi", pe.get_data(caller, 5))
        if opcode != 0xe8 or caller + 5 + relative != callee:
            raise RuntimeError(f"Unexpected call at {caller:x}")
    for site, label in [(0x2CB5224, b"IVRSystem_026"), (0x18FEBBE, b"BuildViewFrustum"),
                        (0x991C50, b"UI_PHOTO_SAVED_TO"), (0x2DFB61F, b"CameraGroup"),
                        (0x2DFB633, b"Camera"), (0x2DFB65E, b"LeftEyeCamera"),
                        (0x2DFB675, b"RightEyeCamera"), (0x2DF55B6, b"HDRICamera")]:
        raw = pe.get_data(site, 7)
        target = site + 7 + struct.unpack_from("<i", raw, 3)[0]
        if raw[1] != 0x8d or pe.get_string_at_rva(target) != label:
            raise RuntimeError(f"Unexpected label at {site:x}")
    directory = pe.OPTIONAL_HEADER.DATA_DIRECTORY[3]
    entries = list(struct.iter_unpack("<III", pe.get_data(directory.VirtualAddress, directory.Size)))
    for site, root in [(0x98C768, 0x98BCE0), (0x98C92A, 0x98BCE0),
                       (0x190DEE4, 0x190C430), (0x18FEBBE, 0x18FD600)]:
        start, _, unwind = next(e for e in entries if e[0] <= site < e[1])
        while (pe.get_data(unwind, 1)[0] >> 3) & 4:
            slots = pe.get_data(unwind + 2, 1)[0]
            chained = unwind + 4 + ((slots + 1) & ~1) * 2
            start, _, unwind = struct.unpack("<III", pe.get_data(chained, 12))
        if start != root:
            raise RuntimeError(f"Unexpected unwind parent for {site:x}")


def load_game_exe(path):
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != EXPECTED:
        raise ValueError("Requires the stock Steam build 26540391 executable")
    return pefile.PE(data=data, fast_load=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("game_exe", type=Path)
    args = parser.parse_args()
    try:
        pe = load_game_exe(args.game_exe)
    except ValueError as error:
        parser.error(str(error))
    normal = (0, 0, 0, 1)
    cases = [
        (0, 1, 1, 0, normal, 1), (5, 1, 1, 0, normal, 0),
        (0, 0, 1, 0, normal, 0), (0, 1, 0, 0, normal, 0),
        (0, 1, 1, 1, normal, 1), (0, 1, 1, 2, (1, 0, 0, 1), 0),
        (0, 1, 1, 0, (0, 1, 0, 1), 0), (5, 1, 1, 0, (1, 0, 1, 1), 1),
        (0, 1, 1, 0, (0, 0, 0, 0), 0),
    ]
    for case in cases:
        check_pause(pe, *case)
    trial_cases = [
        (5, 1, 1, 0, normal, 1), (5, 0, 1, 0, normal, 0),
        (5, 1, 0, 0, normal, 0), (5, 1, 1, 2, normal, 0),
        (5, 1, 1, 2, (1, 0, 0, 1), 0),
        (5, 1, 1, 0, (0, 1, 0, 1), 0),
        (5, 1, 1, 0, (0, 0, 0, 0), 0),
    ]
    for case in trial_cases:
        check_pause(pe, *case, solo_vr_trial=True)
    for mode, setting, width, height, result in [
        (0, 5, 1920, 1080, (1920, 1080)),
        (5, 5, 1920, 1080, (960, 1080)),
        (5, 0, 1921, 1081, (960, 1081)),
    ]:
        check_size(pe, mode, setting, width, height, result)
    check_static_links(pe)
    for case in ((0x80001, 8, True), (0x7ffff, 8, False), (0x100001, 8, False),
                 (0x80001, 6, False)):
        check_camera_registration(pe, *case)
    for mode in (0, 5):
        for dedicated in (False, True):
            check_view(pe, mode, dedicated)
    measured = json.loads(Path(__file__).with_name("desktop_shutter_714.json").read_text())
    check_view(pe, 0, False, measured)
    for width, height in ((1920, 1080), (1080, 1920), (2048, 2048), (1537, 997)):
        check_mono_frustum(pe, width, height)
        check_stock_lens(pe, 0, width, height, 60, width / height)
        check_stock_lens(pe, 5, width, height, 97, 1.6)
    print("PASS: 9 stock pause, 7 proposed solo VR pause, 3 target sizes, 12 fixture shutters, "
          "3 measured-pose A/B/A shutters, 8 stock lenses, "
          "4 mono frustums, 4 camera factory cases; static links verified.")


if __name__ == "__main__":
    main()
