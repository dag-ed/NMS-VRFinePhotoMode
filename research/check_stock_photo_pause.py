"""Compare the installed build's photo decision with desktop in an offline CPU fixture."""
import argparse
import ctypes as C
from hashlib import sha256
from itertools import product
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[1]
sys.path[:0] = [str(ROOT / "build/analysis-tools"), str(ROOT / "research/vr_photo")]

import pefile
from check_game_paths import APP, OBJECT, STACK, Fixture
from start_steam_photo import GAME
from stock_builds import STOCK_RENDERERS, renderer_for_file
from struct import unpack
import stock_pause_186686 as pause


def mapped_decision(game):
    # Map the PE in the test process without running it or resolving imports.
    kernel = C.WinDLL("kernel32", use_last_error=True)
    load = kernel.LoadLibraryExW
    load.argtypes = [C.c_wchar_p, C.c_void_p, C.c_uint32]
    load.restype = C.c_void_p
    module = load(str(game), None, 1)  # DONT_RESOLVE_DLL_REFERENCES
    if not module:
        raise C.WinError(C.get_last_error())
    try:
        pause.install_on_photo_entry(module)
        pause.install_on_photo_entry(module)  # same process after a mod reload
        return C.string_at(module + pause.DECISION, pause.DECISION_SIZE)
    finally:
        kernel.FreeLibrary.argtypes = [C.c_void_p]
        kernel.FreeLibrary(module)


def run_case(pe, decision, mode, peers, allow, policy, flags):
    f = Fixture(pe)
    f.bytes(pause.DECISION, decision)
    f.original(0x98EA01, 0x98EA2C)  # stock photo exit
    f.original(0x2DD920, 0x2DD95D)  # timestep passed into world update
    f.put(0x6F71768, "Q", APP)
    f.put(APP + 0x969390, "Q", OBJECT)
    f.put(OBJECT, "Q", OBJECT + 0x1000)
    f.put(OBJECT + 0x1030, "Q", OBJECT + 0x2000)
    f.stub(OBJECT + 0x2000, lambda: f.reg("RAX", policy))
    f.stub(0x1CBA30, lambda: f.reg("RAX", 0x6EF5650))
    f.put(0x6EF5660, "I", mode)
    f.put(0x5351A5B, "B", allow)
    f.prepare(APP + 0x95E968, 32 * 8)
    for slot, state in peers:
        address = OBJECT + 0x10000 * (slot + 1)
        f.put(APP + 0x95E968 + slot * 8, "Q", address)
        f.put(address + 0x9FC0, "B", state)
    f.put(0x6F7D004, "7B", 0, flags[0], flags[1], 0, flags[2], 0, flags[3])
    f.reg("RSI", 1)
    f.reg("R13", 0)
    f.run(pause.DECISION, pause.DECISION + pause.DECISION_SIZE)

    def snapshot():
        f.reg("RSP", STACK)
        f.reg("XMM1", 0x3C888889)
        f.run(0x2DD920, 0x2DD95D)
        return bytes(f.cpu.mem_read(0x6F7D004, 7)), f.reg("XMM1")

    before_exit = snapshot()
    f.run(0x98EA01, 0x98EA2C)
    return before_exit, snapshot()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--game", type=Path, default=GAME, help="path to the supported NMS.exe")
    parser.add_argument("--rust-decision", type=Path, help="decision bytes from the Rust offline test")
    args = parser.parse_args()
    game = args.game.resolve(strict=True)
    if sha256(game.read_bytes()).hexdigest() not in STOCK_RENDERERS:
        raise ValueError("Unsupported game build")
    pe = pefile.PE(str(game), fast_load=True)
    renderer = renderer_for_file(game)
    for after, target in ((0x991964, renderer.draw), (0x99240E, renderer.readback),
                          (renderer.submit_return, 0x187BB00), (0x98DCF8, 0x187A870)):
        call = pe.get_data(after - 5, 5)
        assert call[0] == 0xE8 and after + unpack("<i", call[1:])[0] == target
    stock = pe.get_data(pause.DECISION, pause.DECISION_SIZE)
    modified = mapped_decision(game)
    assert stock != modified
    if args.rust_decision is not None:
        rust_decision = args.rust_decision.read_bytes()
        assert rust_decision == modified, "The Rust and Python pause decisions differ"
        modified = rust_decision
    cases = 0
    for peers, mode, allow, policy, flags in product(
            ((), ((0, 1),), ((31, 2),), ((0, 3), (31, 2))),
            (0, 5), (0, 1), (0, 1), product((0, 1), repeat=4)):
        reference_mode = 0 if mode == 5 else mode
        expected = run_case(pe, stock, reference_mode, peers, allow, policy, flags)
        actual = run_case(pe, modified, mode, peers, allow, policy, flags)
        assert actual == expected, (peers, mode, allow, policy, flags, actual, expected)
        cases += 1
    print(f"Verified {cases} native entry, timestep and exit comparisons")


if __name__ == "__main__":
    main()
