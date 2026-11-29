"""Steam launch option for the installed NMS VR photo trial on this PC."""
from datetime import datetime
from contextlib import contextmanager
import hashlib
import msvcrt
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile

# Steam keeps this entry point when a packaged release is selected on this PC.
# Resolve its imports from the extracted ZIP before loading any development modules.
if __name__ == "__main__":
    selection = Path(__file__).with_name("steam_photo_release.txt")
    if selection.is_file():
        import runpy

        release = (selection.parent / selection.read_text(encoding="utf-8").strip()).resolve(strict=True)
        sys.path[0] = str(release)
        runpy.run_path(str(release / "start_steam_photo.py"), run_name="__main__")
        sys.exit(0)

from vr_photo.stock_builds import STOCK_RENDERERS
from build_sized_photo_pipeline import clear_previous_scene, sized_scene
from vr_photo.photo_core import LAUNCH_RESOLUTION, Settings


GAME = Path(r"E:\SteamLibrary\steamapps\common\No Man's Sky\Binaries\NMS.exe")
MOD = Path(__file__).resolve().parent / "vr_photo"
PHOTO_MOD_ENABLED = True
MASK_TRIAL = "NMSVR_PhotoNeutral_714"
MASK_HASH = "2d5bfc93deba60750c46fd867dca257875ac47fb7d41a1000ec6a630d81d9b91"
COMPARE_SHADER = Path("SHADERS/CODE/BIN/PC/UI_FRAG_SCREENEFFECT_VR_0.SPV")
SHADER_HASH = "c026997e81959ce8176199f4022565f1ab690ac38a5a4de2bf112efcaec35433"
PRIVATE_TRIAL = "NMSVR_PhotoPrivate_714"
ALLOCATION_TRIAL = "NMSVR_PhotoAllocation_714"
STANDARD_CONTROL = "NMSVR_PhotoControl_714"
RETAINED_TRIAL = "NMSVR_PhotoRetained_714"
RETAINED_CAMERA_TRIAL = "NMSVR_PhotoRetainedCamera_714"
SKY_STAGE_TRIAL = "NMSVR_PhotoSkyStages_714"
CLOUD_STAGE_TRIAL = "NMSVR_PhotoCloudStage_714"
STOCK_SIZE_TRIAL = "NMSVR_PhotoStockSize_714"
STOCK_EFFECTS = "NMSVR_PhotoStockEffects_186686"
CLOUD_PIPELINE_HASH = "3a46bbabdd380a2cb5b204e00465abc3d50ffe9b6efaff593f78f3ab008ebdd7"
TRIAL_PROFILES = {MASK_TRIAL: "--no-vignette", PRIVATE_TRIAL: "--private-camera",
                  ALLOCATION_TRIAL: "--allocation-only", STANDARD_CONTROL: "--standard-control",
                  RETAINED_TRIAL: "--retain-pipeline", RETAINED_CAMERA_TRIAL: "--retained-camera",
                  SKY_STAGE_TRIAL: "--sky-stages", CLOUD_STAGE_TRIAL: "--cloud-stage",
                  STOCK_SIZE_TRIAL: "--photo-size", STOCK_EFFECTS: "--stock-effects"}
PRIVATE_PIPELINE = Path("PIPELINES/PHOTOMONO714.BIN")
PRIVATE_SHADER_HASH = "292bef86ec74776347846b6e45188710a78afde0243cb2689745d7e72b83b2c9"
VIGNETTE = re.compile(rb'<Property\s+name="VRVignetteStrength"\s+value="([0-9.]+)"')
NORMAL_VIGNETTE = b"80.000000"
TEST_VIGNETTE = b"0.000000"


def trial_assets(name):
    if name == STOCK_EFFECTS:
        shaders = Path("SHADERS/CODE/BIN/PC")
        return {
            Path("PIPELINES/PIPELINEDEFERREDVR.BIN"): "b45da657efffb381edf36894f7dd91bd5c8b4aa206cffde2e539b096c02d60e6",
            Path("SHADERS/UI.SHADER.BIN"): "8e108cf6b7f33621bcb8e8308df24805900ed4c1fa3382f91f4a850199a7e606",
            shaders / "UI_VERT_NMSPHOTO_VR_0.SPV": "5111457c063dd643790483d22c8332a575c14ecadefd242fc10ceed28671283f",
            shaders / "UI_FRAG_SCREENEFFECT_VR_0.SPV": "8a8368b5c0d57e8f6b9a88d42727cd5a3e01fa25f4770b32ce602551a3e8b7cf",
            shaders / "UI_COMP_SCREENEFFECT_VR_0.SPV": "d4cf086bc663868bb313449221c26ad8539d13fa63077676d3f4efbc547906c8",
            shaders / "UI_FRAG_NMSPHOTO_VR_0.SPV": "cb375c9b7018d1daf2b32ebca597e33f29520fbb52c7b72253bc43d46e5b5c31",
            shaders / "UI_COMP_NMSPHOTO_VR_0.SPV": "230d878ca35e307664d4c0311c0c5ec47f594d16bbe2b6456b0f89604d57ae99",
        }
    if name == STOCK_SIZE_TRIAL:
        return {}
    if name == MASK_TRIAL:
        return {Path("PIPELINES/PIPELINEDEFERREDVR.BIN"): MASK_HASH, COMPARE_SHADER: SHADER_HASH}
    pipeline_hash = CLOUD_PIPELINE_HASH if name == CLOUD_STAGE_TRIAL else MASK_HASH
    return {PRIVATE_PIPELINE: pipeline_hash, COMPARE_SHADER: PRIVATE_SHADER_HASH}


def vignette_match(content):
    matches = list(VIGNETTE.finditer(content))
    if len(matches) != 1:
        raise ValueError("Expected one VR vignette setting")
    return matches[0]


def set_vignette(path, value):
    content = path.read_bytes()
    match = vignette_match(content)
    if match[1] != value:
        replacement = content[:match.start(1)] + value + content[match.end(1):]
        with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as tmp:
            temp_path = Path(tmp.name)
            tmp.write(replacement)
        try:
            os.replace(temp_path, path)
        finally:
            temp_path.unlink(missing_ok=True)
    if vignette_match(path.read_bytes())[1] != value:
        raise RuntimeError("Vignette setting readback failed")


def vr_requested(arguments):
    args = [arg.lower() for arg in arguments]
    return any(arg == "-hmdenable=1" or
               (arg == "-hmdenable" and args[i+1:i+2] == ["1"])
               for i, arg in enumerate(args))


@contextmanager
def one_run_mask(data, is_vr, log, *, game_environment=None):
    pending = [name for name in TRIAL_PROFILES
               if (data / (name + ".nextVR")).exists() or (data / "MODS" / name).exists()]
    if len(pending) > 1:
        raise RuntimeError("Conflicting VR photo trials")
    name = pending[0] if pending else STOCK_EFFECTS
    recurring = name == STOCK_EFFECTS and PHOTO_MOD_ENABLED
    private = name != MASK_TRIAL
    staged = data / (name + ".nextVR")
    active = data / "MODS" / name
    finished = data / (name + ".completed")
    settings = data.parent / "Binaries" / "SETTINGS" / "GCUSERSETTINGSDATA.MXML"
    if not (active.exists() or (is_vr and (staged.exists() or (recurring and finished.exists())))):
        yield False
        return

    import psutil
    with (MOD / "logs" / "mask-trial.lock").open("a+b") as lock:
        lock.seek(0)
        msvcrt.locking(lock.fileno(), msvcrt.LK_NBLCK, 1)
        if any((p.info["name"] or "").lower() == "nms.exe" for p in psutil.process_iter(["name"])):
            raise RuntimeError("NMS is already running during the mask comparison")
        def verify(folder):
            assets = trial_assets(name)
            if {p.relative_to(folder) for p in folder.rglob("*") if p.is_file()} != assets.keys():
                raise RuntimeError("Unexpected trial contents")
            if (folder != finished and finished.exists()) or any(
                    hashlib.sha256((folder / file).read_bytes()).hexdigest() != digest
                    for file, digest in assets.items()):
                raise RuntimeError("Unexpected photo trial assets or completed directory")

        if active.exists():
            if name == STOCK_EFFECTS:
                clear_previous_scene(active)
            verify(active)
            if not private:
                set_vignette(settings, NORMAL_VIGNETTE)
            active.rename(finished)
            print("Recovered previous photo trial", file=log, flush=True)
        if recurring and not staged.exists():
            staged = finished
        if not (is_vr and staged.exists()):
            yield False
            return
        verify(staged)
        renderer = (STOCK_RENDERERS.get(hashlib.sha256((data.parent / "Binaries/NMS.exe").read_bytes()).hexdigest())
                    if name == STOCK_EFFECTS else None)
        if name == STOCK_EFFECTS and renderer is None:
            print("Stock effects skipped: game build changed", file=log, flush=True)
            yield False
            return
        strength = vignette_match(settings.read_bytes())[1] if name != STOCK_SIZE_TRIAL else None
        if not private and strength != NORMAL_VIGNETTE:
            raise ValueError("VR vignette changed since comparison was prepared")
        staged.rename(active)
        try:
            verify(active)
            if name == STOCK_SIZE_TRIAL:
                print("Verified stock camera size trial: no rendering assets", file=log, flush=True)
            elif name == STOCK_EFFECTS:
                print("Verified stock shutter effects assets; user vignette", strength.decode(), file=log, flush=True)
            elif private:
                print("Verified private camera assets; user vignette", strength.decode(), file=log, flush=True)
            else:
                set_vignette(settings, TEST_VIGNETTE)
                print("Verified before launch: tagged photo vignette correction, mask override and VR vignette 0", file=log, flush=True)
            print("Selected photo trial:", TRIAL_PROFILES[name], file=log, flush=True)
            if renderer and renderer.sized_scene:
                photo = Settings(MOD / "photo_settings.json", data.parent / "Binaries/NMS.exe")
                resolution = f"{photo.width}x{photo.height}"
                print(f"Photo resolution: {resolution} ({photo.resolution_source})", file=log, flush=True)
                if game_environment is not None:
                    # The injected mod uses the same size that named this pipeline,
                    # even if the desktop graphics file changes during startup.
                    game_environment[LAUNCH_RESOLUTION] = resolution
                with sized_scene(active, photo):
                    yield TRIAL_PROFILES[name]
            else:
                yield TRIAL_PROFILES[name]
        finally:
            if not private:
                set_vignette(settings, NORMAL_VIGNETTE)
            active.rename(finished)
            if recurring:
                print("Stock shutter effects ready for the next VR launch", file=log, flush=True)
            else:
                print("Verified after exit: private trial removed" if private else
                      "Verified after exit: mask override removed and VR vignette 80 restored", file=log, flush=True)


def launch(arguments, log):
    if not arguments or Path(arguments[0]).resolve() != GAME:
        raise ValueError("Expected the Steam launch command for the installed NMS.exe.")
    environment = os.environ.copy()
    environment.pop(LAUNCH_RESOLUTION, None)
    with one_run_mask(GAME.parent.parent / "GAMEDATA", vr_requested(arguments[1:]), log,
                      game_environment=environment) as compare:
        result = launch_game(arguments, log, compare, environment=environment)
    if compare and compare not in (TRIAL_PROFILES[STOCK_SIZE_TRIAL], TRIAL_PROFILES[STOCK_EFFECTS]):
        processor = Path(__file__).with_name("compare_brightness.py")
        subprocess.run([sys.executable, str(processor), "--neutralize"], stdout=log, stderr=log, check=True)
    return result


def launch_game(arguments, log, compare=False, *, environment=None):
    game = subprocess.Popen([str(GAME), *arguments[1:]], cwd=GAME.parent, env=environment)
    if not vr_requested(arguments[1:]):
        print("Desktop launch", file=log, flush=True)
        return game.wait()
    if not PHOTO_MOD_ENABLED:
        print("VR launch with photo mod disabled", file=log, flush=True)
        return game.wait()

    # Let the game's own startup run before invoking the same NMS.py loader
    # used for the 7.14 smoke test. Only this launch owns the helper.
    try:
        return game.wait(timeout=15)
    except subprocess.TimeoutExpired:
        pass
    loader = Path(sys.executable).with_name("python.exe")
    profile = compare or "--steam-default"
    print(f"Starting VR photo profile {profile} for game PID {game.pid}", file=log, flush=True)
    helper = subprocess.Popen([str(loader), "-u", str(MOD / "launch.py"), "--game", str(GAME), profile],
                              cwd=MOD, stdout=log, stderr=subprocess.STDOUT,
                              creationflags=subprocess.CREATE_NO_WINDOW)
    result = game.wait()
    try:
        helper.wait(timeout=10)
    except subprocess.TimeoutExpired:
        helper.terminate()
        helper.wait()
    return result


if __name__ == "__main__":
    if len(sys.argv) > 1:
        candidate = Path(sys.argv[1]).resolve()
        if (candidate.name.lower() != "nms.exe" or candidate.parent.name.lower() != "binaries"
                or not (candidate.parent.parent / "GAMEDATA").is_dir()):
            sys.exit("Expected the Steam launch command for No Man's Sky.")
        GAME = candidate
    logs = MOD / "logs"
    logs.mkdir(exist_ok=True)
    with (logs / "steam-launch.log").open("a", encoding="utf-8") as stream:
        print(f"{datetime.now().isoformat(timespec='seconds')} Steam launch", file=stream, flush=True)
        try:
            sys.exit(launch(sys.argv[1:], stream))
        except Exception:
            import traceback
            traceback.print_exc(file=stream)
            sys.exit(1)
