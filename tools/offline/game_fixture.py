"""Offline x86-64 fixture shared by the supported-build comparisons."""
import struct
from hashlib import file_digest

from unicorn import Uc, UC_ARCH_X86, UC_MODE_64, UC_HOOK_CODE
from unicorn import x86_const as x

SUPPORTED_BUILD = "6b656b4f213c0f310e5a5b89f684829913f21812b67cae8aa846c480d0f12521"
STACK = 0x20000008
APP = 0x30000000
OBJECT = 0x40000000
RETURN = 0x50000000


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


def supported_game(path):
    game = path.resolve(strict=True)
    with game.open("rb") as stream:
        if file_digest(stream, "sha256").hexdigest() != SUPPORTED_BUILD:
            raise ValueError("Unsupported game build (expected internal build 187408)")
    return game
