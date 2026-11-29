"""Compare stock and trial chest selection without launching NMS or opening a save."""
import argparse
import ctypes as C
from hashlib import file_digest
from itertools import product
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "build/analysis-tools"))
import pefile
from check_game_paths import Fixture, OBJECT, RETURN, STACK
from start_steam_photo import GAME

LOCAL, NETWORK, FULL_SIM = 0x4B1EC78, 0x4B20E10, 0x4B20948
START, END = 0x154EB2E, 0x154EB77
HANDLE = 0x80007


def run(pe, base, tables, model, vr, equipped, remote_vr, library=()):
    f = Fixture(pe)
    for lo, hi in ((START, END), (0x2DEBF0, 0x2DEC05), (0x1CF2E0, 0x1CF2E3),
                   (0x328C50, 0x328C58)):
        f.bytes(base + lo, pe.get_data(lo, hi - lo))
    for address, data in library:
        f.bytes(address, data)
    player = OBJECT + 0x2000
    f.put(player, "Q", base + model)
    f.put(player + 0xA01E, "B", remote_vr)
    f.put(OBJECT, "Q", player)
    f.put(base + model + 0x30, "Q", tables[model])
    f.put(OBJECT + 0x10010, "I", 5 if vr else 1)
    f.stub(base + 0x1CBA30, lambda: f.reg("RAX", OBJECT + 0x10000))
    f.stub(base + 0x2C53850, lambda: f.put(f.reg("RCX"), "I", HANDLE if equipped else 0x7FFFF))
    disabled = []
    f.stub(base + 0x1882880, lambda: disabled.append((f.reg("RCX"), f.reg("RDX"))))
    f.reg("RBX", OBJECT)
    f.reg("RBP", STACK - 0x500)
    f.run(base + START, base + END)
    # The same virtual query, invoked outside chest selection, must still
    # return the real device mode.
    f.reg("RCX", player)
    f.run(tables[model], RETURN)
    return disabled, f.reg("RAX") & 255


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--game", type=Path, default=GAME)
    parser.add_argument("--dll", type=Path, default=ROOT / "build/vr-chest/vr_chest_armour.dll")
    args = parser.parse_args()
    game = args.game.resolve(strict=True)
    with game.open("rb") as stream:
        assert file_digest(stream, "sha256").hexdigest() == "966bad4d8a665dd65a593c5e55f0a8e8b5029ffaae176f016c4b283a46630075"
    kernel = C.WinDLL("kernel32", use_last_error=True)
    kernel.LoadLibraryExW.argtypes = [C.c_wchar_p, C.c_void_p, C.c_uint32]
    kernel.LoadLibraryExW.restype = C.c_void_p
    base = kernel.LoadLibraryExW(str(game), None, 1)  # No game initialization
    if not base:
        raise C.WinError(C.get_last_error())
    def slots():
        return {t: C.c_void_p.from_address(base + t + 0x30).value for t in (LOCAL, NETWORK, FULL_SIM)}
    before = slots()
    dll_path = args.dll.resolve(strict=True)
    dll = C.CDLL(str(dll_path))
    assert dll.install_vr_chest_armour() == 0
    after = slots()
    assert dll.install_vr_chest_armour() == 0 and slots() == after
    assert [t for t in before if before[t] != after[t]] == [LOCAL]
    with pefile.PE(str(dll_path), fast_load=True) as image:
        library = []
        for section in image.sections:
            if section.Name.rstrip(b"\0") in (b".text", b".rdata", b".data"):
                start = dll._handle + section.VirtualAddress
                library.append((start, C.string_at(start, section.Misc_VirtualSize)))
    with pefile.PE(str(game), fast_load=True) as pe:
        cases = 0
        for model, vr, equipped, remote_vr in product(before, (False, True), (False, True), (False, True)):
            args = model, vr, equipped, remote_vr
            stock = run(pe, base, before, *args)
            trial = run(pe, base, after, *args, library)
            predicate = vr if model == LOCAL else model == FULL_SIM and remote_vr
            assert stock == ([(HANDLE, 0)] if predicate and equipped else [], int(predicate)), args
            assert trial == (([], stock[1]) if model == LOCAL else stock), args
            cases += 1
    print(f"{cases} stock/trial cases passed with the compiled DLL, including unrelated callers.")


if __name__ == "__main__":
    main()
