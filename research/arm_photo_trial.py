"""Stage the verified one-run photo trial outside the active game MODS folder."""
from hashlib import sha256
from pathlib import Path
import shutil
import tempfile
from xml.etree import ElementTree

import psutil

from start_steam_photo import (ALLOCATION_TRIAL, CLOUD_STAGE_TRIAL, GAME, MASK_HASH, MASK_TRIAL, NORMAL_VIGNETTE,
                              PRIVATE_PIPELINE, PRIVATE_TRIAL, STANDARD_CONTROL, STOCK_EFFECTS, TRIAL_PROFILES, trial_assets, vignette_match)


def arm(root, source, private=False, allocation_only=False, standard_control=False):
    name = PRIVATE_TRIAL if private else MASK_TRIAL
    if allocation_only or standard_control:
        name = STANDARD_CONTROL if standard_control else ALLOCATION_TRIAL
    return stage_trial(root, source, name)


def stage_trial(root, source, name):
    if name not in TRIAL_PROFILES:
        raise ValueError("Unknown photo trial")
    private = name != MASK_TRIAL
    data = root / "GAMEDATA"
    next_run = data / (name + ".nextVR")
    finished = data / (name + ".completed")
    assets = trial_assets(name)
    if any((p.info["name"] or "").lower() == "nms.exe" for p in psutil.process_iter(["name"])):
        raise RuntimeError("NMS is running")
    if any(p.exists() for trial in TRIAL_PROFILES
           for p in (data / (trial + ".nextVR"), data / "MODS" / trial)):
        raise FileExistsError("Trial directory already exists")
    settings = root / "Binaries/SETTINGS"
    if not private and vignette_match((settings / "GCUSERSETTINGSDATA.MXML").read_bytes())[1] != NORMAL_VIGNETTE:
        raise ValueError("Vignette baseline changed")
    if assets:
        mods = ElementTree.parse(settings / "GCMODSETTINGS.MXML")
        if [p.get("value") for p in mods.findall("./Property[@name='DisableAllMods']")] != ["false"]:
            raise ValueError("Mods are disabled")
    previous = None
    if finished.exists():
        files = {p.relative_to(finished) for p in finished.rglob("*") if p.is_file()}
        hashes = {p: sha256((finished / p).read_bytes()).hexdigest() for p in files}
        if hashes == assets:
            finished.rename(next_run)
            return next_run
        if name != STOCK_EFFECTS:
            raise ValueError("Completed trial differs from the verified assets")
        shaders = Path("SHADERS/CODE/BIN/PC")
        half_width_fog = assets.copy()
        half_width_fog[Path("PIPELINES/PIPELINEDEFERREDVR.BIN")] = "848eb167d119c42498b80aeb0c321d75ac2045e715056fd28b8770b83b6a020d"
        stock_alpha = assets.copy()
        stock_alpha[Path("PIPELINES/PIPELINEDEFERREDVR.BIN")] = "012f5bfb9f8eb06cd8b542c2b26ae7f62f169ac42773739673c2c5656b3ba8e3"
        photo_only = stock_alpha.copy()
        del photo_only[shaders / "UI_FRAG_SCREENEFFECT_VR_0.SPV"]
        del photo_only[shaders / "UI_COMP_SCREENEFFECT_VR_0.SPV"]
        if hashes == half_width_fog:
            previous = data / (name + ".half-width-fog")
        elif hashes == stock_alpha:
            previous = data / (name + ".dispatch-alpha")
        elif hashes == photo_only:
            previous = data / (name + ".photo-alpha")
        else:
            old = photo_only.copy()
            old[shaders / "UI_FRAG_NMSPHOTO_VR_0.SPV"] = "7dc7cdca44d263927aa66d1d5ae9d3d5165ed8b605d0393e8721f8bd750cc891"
            old[shaders / "UI_COMP_NMSPHOTO_VR_0.SPV"] = "ce8baf2925d72495a4ed752cb653634a06b2b8746d1538c8cd742392cb380c8e"
            if hashes != old:
                raise ValueError("Completed trial differs from the verified assets")
            previous = data / (name + ".pre-alpha")
    with tempfile.TemporaryDirectory(dir=data, prefix=name + ".preparing-") as tmp:
        payload = Path(tmp) / name
        payload.mkdir()
        for file, expected in assets.items():
            dest = payload / file
            dest.parent.mkdir(parents=True, exist_ok=True)
            if name == CLOUD_STAGE_TRIAL and file == PRIVATE_PIPELINE:
                baseline = (source / file).read_bytes()
                disabled = b'<Stage id="CloudsForWorlds" enabled="false">'
                if sha256(baseline).hexdigest() != MASK_HASH or baseline.count(disabled) != 1:
                    raise ValueError("Unexpected cloud stage baseline")
                dest.write_bytes(baseline.replace(disabled, b'<Stage id="CloudsForWorlds" enabled="true">'))
            else:
                shutil.copyfile(source / file, dest)
            if sha256(dest.read_bytes()).hexdigest() != expected:
                raise ValueError(f"Hash mismatch: {file.name}")
        if previous is not None:
            finished.rename(previous)
        try:
            payload.rename(next_run)
        except OSError:
            if previous is not None:
                previous.rename(finished)
            raise
    return next_run


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    for name, flag in TRIAL_PROFILES.items():
        mode.add_argument(flag, dest="trial", action="store_const", const=name)
    parser.set_defaults(trial=MASK_TRIAL)
    name = parser.parse_args().trial
    build = Path(__file__).resolve().parents[1] / "build"
    source = build / "no-vignette" / MASK_TRIAL if name == MASK_TRIAL else build / "private-camera" / PRIVATE_TRIAL
    if name == STOCK_EFFECTS:
        source = build / "stock-effects-mod-186686"
    print("Armed", stage_trial(GAME.parent.parent, source, name))
