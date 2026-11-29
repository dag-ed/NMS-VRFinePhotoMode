"""Extract the installed game's portal icons and fonts for the VR photo overlay."""
import argparse
from pathlib import Path
import subprocess
import sys
import tempfile

from PIL import Image


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("banks", type=Path)
    parser.add_argument("hgpaktool", nargs="?", type=Path)
    parser.add_argument("--output", type=Path,
                        default=Path(__file__).resolve().parents[1] / "build/vr-address-assets")
    args = parser.parse_args()
    banks = args.banks.resolve()
    tool = ([args.hgpaktool.resolve()] if args.hgpaktool else
            [sys.executable, "-c", "from hgpaktool.cli import run; run()"])
    output = args.output.resolve()
    output.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output) as tmp:
        source = Path(tmp)
        def extract(bank, name):
            subprocess.run([*tool, "-q", "-U", "-f", name, "-O", source, banks / bank],
                           cwd=source, check=True)
        icons = "textures/ui/frontend/icons/update3"
        extract("NMSARC.TexUI.pak", icons + "/portalsymbol.*.dds")
        atlas = Image.new("L", (256 * 16, 256))
        for i in range(16):
            with Image.open(source / icons / f"portalsymbol.{i:x}.dds") as icon:
                assert icon.size == (256, 256)
                atlas.paste(icon.convert("RGBA").getchannel("A"), (i * 256, 0))
        atlas.save(source / "portals.png")
        for name in ("gamefont.ttf", "japanesefont.ttf", "koreanfont.ttf"):
            path = "fonts/game/" + name
            extract("NMSARC.fonts.pak", path)
            (source / path).replace(output / name)
        (source / "portals.png").replace(output / "portals.png")


if __name__ == "__main__":
    main()
