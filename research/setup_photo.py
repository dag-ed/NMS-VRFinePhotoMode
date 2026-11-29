"""Prepare the packaged VR photo mod using the local Steam installation."""
import argparse
from hashlib import file_digest
import os
from pathlib import Path
import re
import shutil
import struct
import subprocess
import sys
from tempfile import TemporaryDirectory
import winreg

from build_stock_photo_effects import STOCK, PIPELINE, build
from photo_environment import ensure_environment
from start_steam_photo import STOCK_EFFECTS, trial_assets
from vr_photo.stock_builds import BUILD_186923


ROOT = Path(__file__).resolve().parent
FONT_AND_GLYPH_FILES = ("portals.png", "gamefont.ttf", "japanesefont.ttf", "koreanfont.ttf")


def steam_game():
    steam = Path(os.environ.get("ProgramFiles(x86)", "C:/Program Files (x86)")) / "Steam"
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\Valve\Steam") as key:
            steam = Path(winreg.QueryValueEx(key, "SteamPath")[0])
    except OSError:
        pass
    libraries = [steam]
    index = steam / "steamapps/libraryfolders.vdf"
    if index.is_file():
        paths = re.findall(r'"path"\s+"((?:[^"\\]|\\.)+)"', index.read_text(encoding="utf-8-sig"))
        libraries.extend(Path(path.replace("\\\\", "\\")) for path in paths)
    found = set()
    for library in libraries:
        apps = library / "steamapps"
        manifest = apps / "appmanifest_275850.acf"
        if not manifest.is_file():
            continue
        match = re.search(r'"installdir"\s+"([^"]+)"', manifest.read_text(encoding="utf-8-sig"))
        if match:
            path = apps / "common" / match[1]
            if (path / "Binaries/NMS.exe").is_file():
                found.add(path.resolve())
    if len(found) != 1:
        raise ValueError("Specify the No Man's Sky installation directory with --game.")
    return found.pop()


def verify_assets(folder):
    expected = trial_assets(STOCK_EFFECTS)
    actual = {file.relative_to(folder) for file in folder.rglob("*") if file.is_file()}
    if actual != set(expected):
        raise ValueError(f"Unexpected renderer files in {folder}.")
    for file, digest in expected.items():
        with (folder / file).open("rb") as stream:
            if file_digest(stream, "sha256").hexdigest() != digest:
                raise ValueError(f"Unexpected renderer contents in {folder / file}.")


def generate_assets(banks, python, work):
    extractor = python.with_name("hgpaktool.exe")
    stock = work / "stock"
    stock.mkdir()
    for file in STOCK:
        bank = "NMSARC.pipelines.pak" if file == PIPELINE else "NMSARC.Shaders.pak"
        subprocess.run([extractor, "-q", "-U", "-f", file.as_posix().lower(), "-O", stock, banks / bank],
                       cwd=stock, check=True)
    generated = work / "renderer"
    build(stock, generated)
    verify_assets(generated)
    glyphs = work / "glyphs"
    subprocess.run([python, ROOT / "prepare_vr_address_assets.py", banks, extractor, "--output", glyphs],
                   check=True)
    return generated, glyphs


def install_assets(game, generated, glyphs):
    data = game / "GAMEDATA"
    renderer = data / (STOCK_EFFECTS + ".completed")
    if renderer.exists():
        verify_assets(renderer)
    else:
        # Publish the complete, verified folder with a same-volume rename.
        with TemporaryDirectory(dir=data) as temp:
            staged = Path(temp) / renderer.name
            shutil.copytree(generated, staged)
            staged.rename(renderer)
    (data / "MODS").mkdir(exist_ok=True)
    target = ROOT / "vr_photo/assets"
    target.mkdir(exist_ok=True)
    for name in FONT_AND_GLYPH_FILES:
        (glyphs / name).replace(target / name)


def show_launch_option(python, *, copy=False):
    option = f'"{python.with_name("pythonw.exe")}" "{ROOT / "start_steam_photo.py"}" %command%'
    print("\nSteam launch option:")
    print(option)
    if copy:
        try:
            clip = Path(os.environ["SystemRoot"]) / "System32/clip.exe"
            subprocess.run([clip], input=option.encode("utf-16"), check=True)
        except (OSError, KeyError, subprocess.CalledProcessError):
            print("Clipboard unavailable. Copy the launch option printed above.")
        else:
            print("Steam launch option copied to the clipboard.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--game", type=Path, help="No Man's Sky installation directory")
    parser.add_argument("--copy-launch-option", action="store_true", help="Copy the Steam launch option")
    args = parser.parse_args()
    if sys.version_info[:2] != (3, 11) or struct.calcsize("P") != 8:
        parser.error("Run this setup using 64-bit Windows Python 3.11.")
    try:
        game = args.game.resolve() if args.game else steam_game()
        with (game / "Binaries/NMS.exe").open("rb") as stream:
            if file_digest(stream, "sha256").hexdigest() != BUILD_186923:
                raise ValueError("This game build is incompatible with this photo mod release.")
        python = ensure_environment(ROOT)
        with TemporaryDirectory(dir=ROOT) as temp:
            generated, glyphs = generate_assets(game / "GAMEDATA/PCBANKS", python, Path(temp))
            install_assets(game, generated, glyphs)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"Setup failed: {error}\n")
    show_launch_option(python, copy=args.copy_launch_option)


if __name__ == "__main__":
    main()
