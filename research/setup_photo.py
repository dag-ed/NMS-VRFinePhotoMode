"""Prepare the packaged VR photo mod using the local Steam installation."""
import argparse
from hashlib import file_digest, sha256
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory
import winreg

from build_sized_photo_pipeline import base_thumbnail_pipeline, make_pipeline
from build_stock_photo_effects import STOCK, PIPELINE, build
from photo_environment import PYTHON_REQUIREMENT, ensure_environment, supported_python
from start_steam_photo import STOCK_EFFECTS, trial_assets
from vr_photo.photo_core import Settings, photo_resolution
from vr_photo.photo_scene import BASE_THUMBNAIL, resource_name
from vr_photo.stock_builds import BUILD_186923


ROOT = Path(__file__).resolve().parent
FONT_AND_GLYPH_FILES = ("portals.png", "gamefont.ttf", "japanesefont.ttf", "koreanfont.ttf")
DLL_PACKAGE = "NMSVR_FinePhotoMode_DLL"
DLL_PROXY = "xinput9_1_0.dll"
PREPARED_SIZE = "dll-photo-size.txt"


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


def verify_assets(folder, expected=None):
    if expected is None:
        expected = trial_assets(STOCK_EFFECTS)
    actual = {file.relative_to(folder) for file in folder.rglob("*") if file.is_file()}
    if actual != set(expected):
        raise ValueError(f"Unexpected renderer files in {folder}.")
    for file, digest in expected.items():
        with (folder / file).open("rb") as stream:
            if file_digest(stream, "sha256").hexdigest() != digest:
                raise ValueError(f"Unexpected renderer contents in {folder / file}.")


def generate_assets(banks, python, work):
    extractor = [python, "-c", "from hgpaktool.cli import run; run()"]
    stock = work / "stock"
    stock.mkdir()
    for file in STOCK:
        bank = "NMSARC.pipelines.pak" if file == PIPELINE else "NMSARC.Shaders.pak"
        subprocess.run([*extractor, "-q", "-U", "-f", file.as_posix().lower(), "-O", stock, banks / bank],
                       cwd=stock, check=True)
    generated = work / "renderer"
    build(stock, generated)
    verify_assets(generated)
    glyphs = work / "glyphs"
    subprocess.run([python, ROOT / "prepare_vr_address_assets.py", banks, "--output", glyphs],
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
    install_glyphs(glyphs)


def install_glyphs(glyphs):
    target = ROOT / "vr_photo/assets"
    target.mkdir(exist_ok=True)
    for name in FONT_AND_GLYPH_FILES:
        (glyphs / name).replace(target / name)


def dll_assets(renderer, size):
    width, height = photo_resolution(*map(int, size.split("x")))
    pipeline = (renderer / "PIPELINES/PIPELINEDEFERREDVR.BIN").read_bytes()
    return {Path(resource_name(width, height)): make_pipeline(pipeline, width, height),
            Path(BASE_THUMBNAIL): base_thumbnail_pipeline(pipeline)}


def install_dll(game, generated, glyphs):
    binaries = game / "Binaries"
    proxy = binaries / DLL_PROXY
    payload = (ROOT / DLL_PROXY).read_bytes()
    if proxy.exists() and proxy.read_bytes() != payload:
        raise ValueError(f"Another DLL already uses {proxy}.")
    mods = game / "GAMEDATA/MODS"
    if (mods / STOCK_EFFECTS).exists():
        raise ValueError("Close the launcher edition and remove any leftover active photo assets before installing the DLL edition.")
    renderer = mods / DLL_PACKAGE
    marker = ROOT / PREPARED_SIZE
    settings = Settings(ROOT / "vr_photo/photo_settings.json", binaries / "NMS.exe")
    size = f"{settings.width}x{settings.height}"
    if renderer.exists():
        # Recover the previous size from the verified files even if an
        # interrupted installation left the settings marker out of date.
        scenes = list((renderer / "PIPELINES").glob("NMSVR_PHOTO_*X*.BIN"))
        previous = re.fullmatch(r"NMSVR_PHOTO_(\d+)X(\d+)\.BIN", scenes[0].name) if len(scenes) == 1 else None
        if not previous:
            raise ValueError(f"Could not identify the installed photo pipeline in {renderer}.")
        known = {path: sha256(data).hexdigest() for path, data in dll_assets(generated, "x".join(previous.groups())).items()}
        verify_assets(renderer, trial_assets(STOCK_EFFECTS) | known)
    for path, data in dll_assets(generated, size).items():
        (generated / path).write_bytes(data)
    mods.mkdir(exist_ok=True)
    install_glyphs(glyphs)
    # Stage the complete renderer before exposing it to the game's MOD scanner.
    with TemporaryDirectory(dir=mods.parent) as temp, TemporaryDirectory(dir=ROOT) as package_temp:
        staged = Path(temp) / DLL_PACKAGE
        shutil.copytree(generated, staged)
        pending_marker = Path(package_temp) / marker.name
        pending_marker.write_text(size + "\n", encoding="ascii")
        pending_proxy = Path(package_temp) / proxy.name
        pending_proxy.write_bytes(payload)
        original = staged.with_suffix(".old")
        if renderer.exists():
            renderer.rename(original)
        published = installed_proxy = False
        try:
            staged.rename(renderer)
            published = True
            if not proxy.exists():
                pending_proxy.rename(proxy)
                installed_proxy = True
            elif proxy.read_bytes() != payload:
                raise ValueError(f"Another DLL already uses {proxy}.")
            pending_marker.replace(marker)
        except (OSError, ValueError):
            if installed_proxy:
                proxy.rename(pending_proxy)
            if published:
                renderer.rename(staged)
            if original.exists():
                original.rename(renderer)
            raise
    print(f"Prepared {size} ({settings.resolution_source}). Start No Man's Sky normally in SteamVR.")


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
    parser.add_argument("--dll", action="store_true", help="Set up the DLL edition")
    args = parser.parse_args()
    if not supported_python():
        parser.error(f"Run this setup using {PYTHON_REQUIREMENT}.")
    try:
        game = args.game.resolve() if args.game else (ROOT.parent.parent if args.dll else steam_game())
        if args.dll:
            import psutil

            if ROOT != game / "Binaries" / DLL_PACKAGE:
                raise ValueError(f"Extract {DLL_PACKAGE} into the game's Binaries folder.")
            if any((entry.info["name"] or "").lower() == "nms.exe" for entry in psutil.process_iter(["name"])):
                raise ValueError("Close No Man's Sky before installing the DLL edition.")
        with (game / "Binaries/NMS.exe").open("rb") as stream:
            if file_digest(stream, "sha256").hexdigest() != BUILD_186923:
                raise ValueError("This game build is incompatible with this photo mod release.")
        python = Path(sys.executable) if args.dll else ensure_environment(ROOT)
        with TemporaryDirectory(dir=ROOT) as temp:
            generated, glyphs = generate_assets(game / "GAMEDATA/PCBANKS", python, Path(temp))
            if args.dll:
                install_dll(game, generated, glyphs)
            else:
                install_assets(game, generated, glyphs)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"Setup failed: {error}\n")
    if not args.dll:
        show_launch_option(python, copy=args.copy_launch_option)


if __name__ == "__main__":
    main()
