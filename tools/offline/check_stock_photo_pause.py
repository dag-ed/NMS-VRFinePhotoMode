"""Compare the Rust photo pause decision with desktop in an offline CPU fixture."""
import argparse
from itertools import product
from pathlib import Path
from struct import unpack

import pefile

from game_fixture import APP, OBJECT, STACK, Fixture, supported_game

DECISION = 0x98D904
DECISION_SIZE = 0xC8
VR_SKIP_DISTANCE = 0x98D999 - DECISION
STOCK_DISTANCE = 0x32


def run_case(pe, decision, mode, peers, allow, policy, flags):
    f = Fixture(pe)
    f.bytes(DECISION, decision)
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
    f.run(DECISION, DECISION + DECISION_SIZE)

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
    parser.add_argument("--game", type=Path, required=True, help="path to the supported NMS.exe")
    parser.add_argument("--rust-decision", type=Path, required=True, help="decision bytes from the Rust offline test")
    args = parser.parse_args()
    game = supported_game(args.game)
    with pefile.PE(str(game), fast_load=True) as pe:
        for after, target in ((0x991964, 0x2DFA350), (0x99240E, 0x2E4BAE0),
                              (0x2DFA57C, 0x187BB00), (0x98DCF8, 0x187A870)):
            call = pe.get_data(after - 5, 5)
            assert call[0] == 0xE8 and after + unpack("<i", call[1:])[0] == target
        stock = pe.get_data(DECISION, DECISION_SIZE)
        modified = args.rust_decision.read_bytes()
        expected = bytearray(stock)
        assert expected[VR_SKIP_DISTANCE] == STOCK_DISTANCE
        expected[VR_SKIP_DISTANCE] = 0
        assert modified == expected, "Unexpected changes to the game pause decision"
        compare_cases(pe, stock, modified)


def compare_cases(pe, stock, modified):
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
