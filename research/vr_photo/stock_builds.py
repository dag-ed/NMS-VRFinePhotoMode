"""Verified stock renderer entry points, keyed by the installed executable's SHA-256."""
from hashlib import file_digest
from pathlib import Path
from typing import NamedTuple


class Renderer(NamedTuple):
    draw: int
    submit_return: int
    readback: int
    sized_scene: bool = False


BUILD_186923 = "966bad4d8a665dd65a593c5e55f0a8e8b5029ffaae176f016c4b283a46630075"

STOCK_RENDERERS = {
    "871f4ecc8a68bb6ec290ffcc5903c8b9adb8d8d2c6325d6cddccde474ed1b8d3":
        Renderer(0x2DF9E20, 0x2DFA04C, 0x2E4B570),
    BUILD_186923:
        Renderer(0x2DFA350, 0x2DFA57C, 0x2E4BAE0, True),
}


def renderer_for_file(path):
    with Path(path).open("rb") as stream:
        digest = file_digest(stream, "sha256").hexdigest()
    return STOCK_RENDERERS[digest]
