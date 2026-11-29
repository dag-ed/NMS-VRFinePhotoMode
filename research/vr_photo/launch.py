"""Load the VR photo mod into the running, supported Steam edition via NMS.py."""
import argparse
import hashlib
from importlib.metadata import version
from pathlib import Path
from xml.etree import ElementTree

import psutil
from pymhf.main import load_mod_file
from stock_builds import BUILD_186923, STOCK_RENDERERS

STOCK_714 = "092236962ee050e419424699b5c343a0173f7773d5ad0866b7ec366d334c07d4"


# On build 186686 both switches select the stock camera with configurable size and solo pause.
CURRENT_CAMERA_PROFILES = {"--steam-default", "--photo-size"}
PROFILES = {
    "--stock-effects": ("stock_effects_186686.py",
        "Select the clean mask and Combine branch for stock VR shutter draws"),
    "--steam-default": ("current_pipeline_trial.py",
        "Use the verified VR camera profile for the installed build"),
    "--load-only": ("load_only.py",
        "Load the diagnostic mod without registering photo hooks"),
    "--update-only": ("update_only.py",
        "Register only the photo-mode state check"),
    "--empty-update": ("update_empty.py",
        "Register the update callback without reading game state"),
    "--scene-slot": ("update_slot.py",
        "Read only the scene pointer slot in the update callback"),
    "--update-argument": ("update_argument.py",
        "Also classify the update argument without dereferencing it"),
    "--photo-state": ("photo_state_probe.py",
        "Observe photo UI transitions without using the update argument"),
    "--pause-trial": ("pause_trial.py",
        "Test solo photo pause and release"),
    "--shutter-probe": ("shutter_probe.py",
        "Also observe the stock photo shutter"),
    "--shutter-finished": ("shutter_finished_probe.py",
        "Also observe screenshot render completion"),
    "--readback-probe": ("readback_probe.py",
        "Observe stock photo dimensions and format"),
    "--photo-size": ("photo_size_trial.py",
        "Apply configured VR photo target dimensions"),
    "--mono-camera": ("mono_camera_trial.py",
        "Test the independent desktop photo camera in VR"),
    "--current-camera": ("current_pipeline_trial.py",
        "Use the active screenshot pipeline for an independent mono camera"),
    "--combine-probe": ("combine_probe.py",
        "Capture one-frame Combine input/output brightness"),
    "--vignette-factor": ("vignette_factor_probe.py",
        "Capture the final vignette multiplier"),
    "--no-vignette": ("no_vignette_trial.py",
        "Test a neutral multiplier on the tagged photo camera"),
    "--private-camera": ("private_camera_trial.py",
        "Use a mask-free pipeline on the photo camera"),
    "--allocation-only": ("pipeline_allocation_trial.py",
        "Acquire and release the private pipeline but render with the standard VR pipeline"),
    "--standard-control": ("standard_control_trial.py",
        "Render the same photos without requesting the private pipeline"),
    "--retain-pipeline": ("retained_pipeline_trial.py",
        "Acquire the private pipeline once, retaining it while using standard VR rendering"),
    "--retained-camera": ("retained_camera_trial.py",
        "Use the retained private pipeline for shutter rendering"),
    "--sky-stages": ("sky_stage_trial.py",
        "Compare standard and private sky stages before each shutter draw"),
    "--cloud-stage": ("sky_stage_trial.py",
        "Verify sky stages with cloud composition enabled in the private pipeline asset"),
}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--game", type=Path, required=True, help="Path to the installed NMS.exe")
    parser.add_argument("--expected-pid", type=int, help="Require the VR process that started the DLL bootstrap")
    diagnostic = parser.add_mutually_exclusive_group()
    for flag, (_, help_text) in PROFILES.items():
        diagnostic.add_argument(flag, dest="profile", action="store_const", const=flag, help=help_text)
    args = parser.parse_args()
    game = args.game.resolve(strict=True)
    if version("nmspy") != "185034.0" or version("pymhf") != "0.2.5":
        parser.error("Requires nmspy 185034.0 and pymhf 0.2.5")
    digest = hashlib.sha256(game.read_bytes()).hexdigest()
    current = digest in STOCK_RENDERERS
    if game.name.lower() != "nms.exe" or not (digest == STOCK_714 or current):
        parser.error("Unrecognized NMS Steam build")
    if args.profile == "--stock-effects" and not current:
        parser.error("Stock shutter effects require a supported stock renderer")
    if current and args.profile not in CURRENT_CAMERA_PROFILES and args.profile != "--stock-effects":
        parser.error("Only stock VR camera profiles are available for this build")
    processes = [p for p in psutil.process_iter(["name","exe"])
                 if (p.info["name"] or "").lower() == "nms.exe"]
    if len(processes) != 1 or Path(processes[0].info["exe"] or "") != game:
        parser.error("Start this copy of No Man's Sky in VR first")
    if args.expected_pid is not None and processes[0].pid != args.expected_pid:
        parser.error("The original VR process has exited.")
    if args.profile != "--stock-effects" or digest != BUILD_186923:
        xml = ElementTree.parse(game.parent / "SETTINGS/GCUSERSETTINGSDATA.MXML")
        if [e.get("value") for e in xml.findall("./Property[@name='Multiplayer']")] != ["false"]:
            parser.error("Disable Multiplayer in NMS before loading this diagnostic profile")
    here = Path(__file__).resolve().parent
    logs = here / "logs"
    logs.mkdir(exist_ok=True)
    module = PROFILES[args.profile][0] if args.profile else "vr_shutter.py"
    if current and args.profile in CURRENT_CAMERA_PROFILES:
        module = "stock_camera_186686.py"
    load_mod_file(str(here / module), {
        "exe": str(game), "start_exe": False, "start_paused": False,
        "interactive_console": False, "internal_mod_dir": None, "gui": {"shown": False},
        "logging": {"shown": False, "log_level": "info", "log_dir": str(logs)},
    })


if __name__ == "__main__":
    main()
