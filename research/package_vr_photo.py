"""Package the current Steam Frame runtime and verify a clean extraction."""
import argparse
from hashlib import sha256
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
from zipfile import ZIP_DEFLATED, ZipFile

from start_steam_photo import STOCK_EFFECTS, trial_assets


def main():
    research = Path(__file__).resolve().parent
    root = research.parent
    name = "NMSVR_Photo_186923_base_photo"
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--chest-armour", action="store_true", help="Build the local VR chest armour trial")
    parser.add_argument("--water-diagnostic", action="store_true", help="Record water data in the VR shutter readback")
    parser.add_argument("--portable", action="store_true", help="Build a distributable ZIP with local setup")
    parser.add_argument("--dll-runtime", type=Path, help="Prepared embedded Python for the DLL edition")
    args = parser.parse_args()
    if args.dll_runtime and not args.portable:
        parser.error("--dll-runtime requires --portable")
    if args.portable:
        if args.water_diagnostic:
            parser.error("--portable is for the standard photo mode.")
        args.chest_armour = True
    if args.water_diagnostic and not args.chest_armour:
        parser.error("--water-diagnostic requires --chest-armour")
    if args.chest_armour:
        name += "_chest_armour"
    name += "_multiplayer_photo_effects"
    if args.water_diagnostic:
        name += "_water_diagnostic"
    if args.portable:
        name = "NMSVR_FinePhotoMode_DLL" if args.dll_runtime else "NMSVR_FinePhotoMode_Windows"
    output = root / "dist" / (name + ".zip")
    output.parent.mkdir(exist_ok=True)
    files = {
        Path("README.md"): research / "README-stock-photo.md",
        Path("Photo-Settings.md"): research / "Photo-Settings.md",
        Path("LICENSE"): root / "LICENSE",
    }
    for filename in ("OpenVR.txt", "MinHook.txt"):
        path = Path("licenses") / filename
        files[path] = root / path
    for filename in ("start_steam_photo.py", "build_sized_photo_pipeline.py"):
        files[Path(filename)] = research / filename
    modules = (
        "launch.py", "vr_shutter.py", "photo_core.py", "photo_scene.py", "photo_settings.json",
        "photo_state_probe.py", "pause_trial.py", "stock_builds.py", "stock_pause_186686.py",
        "stock_camera_186686.py", "stock_effects_186686.py", "photo_address.py", "photo_body.py",
        "photo_frame.py", "photo_frame.dll", "photo_button.dll",
    )
    for filename in modules:
        path = Path("vr_photo") / filename
        files[path] = research / path
    if args.chest_armour:
        profile = Path("vr_photo/stock_effects_186686.py")
        files[profile.with_name("stock_effects_base.py")] = files[profile]
        files[profile] = research / "vr_chest_profile.py"
        files[profile.with_name("vr_chest_armour.dll")] = root / "build/vr-chest/vr_chest_armour.dll"
        files[Path("VR-chest-armour.md")] = research / "VR-chest-armour.md"
    if args.water_diagnostic:
        module = Path("vr_photo/photo_water_diagnostic.py")
        files[module] = research / module
        files[Path("WATER-DIAGNOSTIC.md")] = research / "README-water-diagnostic.md"
    if args.portable:
        files[Path("requirements.txt")] = root / "requirements.txt"
        for filename in ("Install.cmd", "setup_photo.py", "photo_environment.py", "build_stock_photo_effects.py",
                         "build_combine_comparison.py", "prepare_vr_address_assets.py"):
            files[Path(filename)] = research / filename
        if args.dll_runtime:
            files[Path("README.md")] = research / "README-dll-photo.md"
            files[Path("Install.cmd")] = research / "Install-DLL.cmd"
            files[Path("dll_bootstrap.py")] = research / "dll_bootstrap.py"
            files[Path("xinput9_1_0.dll")] = root / "build/xinput9_1_0.dll"
            for source in args.dll_runtime.rglob("*"):
                relative = source.relative_to(args.dll_runtime)
                if source.is_file() and not {"__pycache__", "Scripts", "bin"}.intersection(relative.parts):
                    files[Path("runtime") / relative] = source
    else:
        for filename in ("portals.png", "gamefont.ttf", "japanesefont.ttf", "koreanfont.ttf"):
            files[Path("vr_photo/assets") / filename] = root / "build/vr-address-assets" / filename
        for path, digest in trial_assets(STOCK_EFFECTS).items():
            source = root / "build/stock-effects-mod-186686" / path
            if sha256(source.read_bytes()).hexdigest() != digest:
                raise ValueError(f"Drawing asset differs from the launch profile: {source}")
            files[Path(STOCK_EFFECTS + ".completed") / path] = source

    with TemporaryDirectory(dir=output.parent) as directory:
        if args.water_diagnostic:
            marker = Path(directory) / "water_diagnostic.enabled"
            marker.touch()
            files[Path(marker.name)] = marker
        staged = Path(directory) / output.name
        with ZipFile(staged, "w", compression=ZIP_DEFLATED) as archive:
            for path, source in files.items():
                archive.write(source, name + "/" + path.as_posix())
        with ZipFile(staged) as archive:
            if archive.testzip() or len(archive.namelist()) != len(files):
                raise ValueError("Incomplete archive")
            archive.extractall(Path(directory) / "extracted")
        extracted = Path(directory) / "extracted" / name
        for path, source in files.items():
            if (extracted / path).read_bytes() != source.read_bytes():
                raise ValueError(f"Extraction mismatch: {path}")
        python = extracted / "runtime/python.exe" if args.dll_runtime else sys.executable
        subprocess.run([python, "-I", "-c", """
from pathlib import Path
import sys, ctypes
root = Path.cwd()
sys.path[:0] = [str(root), str(root/'vr_photo')]
import start_steam_photo as launcher
import stock_effects_186686, photo_address
from photo_frame import PhotoFrame
from photo_core import Settings
from build_sized_photo_pipeline import sized_scene
settings = Settings(launcher.MOD / 'photo_settings.json')
assets = root / (launcher.STOCK_EFFECTS + '.completed')
if (root/'setup_photo.py').is_file():
    import setup_photo
    assert (root/'Install.cmd').is_file()
    assert not assets.exists() and not (launcher.MOD/'assets').exists()
    if (root/'runtime').is_dir():
        import os
        import pymhf.main, nmspy, hgpaktool.cli, dll_bootstrap
        assert Path(sys.executable).parent == root/'runtime'
        proxy = ctypes.WinDLL(str(root/'xinput9_1_0.dll'))
        system = ctypes.WinDLL(str(Path(os.environ['SystemRoot'])/'System32/xinput9_1_0.dll'))
        assert proxy._handle != system._handle
        for name in ('XInputGetState', 'XInputSetState', 'XInputGetCapabilities', 'XInputGetDSoundAudioDeviceGuids'):
            getattr(proxy, name)
        assert proxy.XInputGetState(99, ctypes.byref(ctypes.create_string_buffer(16))) == system.XInputGetState(99, ctypes.byref(ctypes.create_string_buffer(16)))
else:
    assert photo_address.ASSETS.resolve() == (launcher.MOD / 'assets').resolve()
    with sized_scene(assets, settings):
        scene, = (assets/'PIPELINES').glob('NMSVR_PHOTO_*X*.BIN')
        expected_water = (root/'water_diagnostic.enabled').is_file()
        assert (b'PHOTO_WATER_DIAGNOSTIC' in scene.read_bytes()) == expected_water
    for label in ('Euclid', 'ユークリッド銀河', '은하'):
        assert photo_address.address_mask(2560, 1440, '0123456789AB', label)
PhotoFrame()
button = ctypes.CDLL(str(launcher.MOD / 'photo_button.dll'))
assert button.install_photo_button() == 0 and button.take_photo_button() == 0
"""], cwd=extracted, check=True)
        staged.replace(output)
    print(f"{output} ({len(files)} files verified)")


if __name__ == "__main__":
    main()
