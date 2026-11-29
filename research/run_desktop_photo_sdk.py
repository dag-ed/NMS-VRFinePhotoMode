"""Load only the workspace desktop photo experiment via the NMS.py mod framework."""
from pathlib import Path
from importlib.metadata import version

from pymhf.main import load_mod_file


if __name__ == "__main__":
    if version("nmspy") != "185034.0" or version("pymhf") != "0.2.5":
        raise ValueError("Unexpected NMS.py or pyMHF version.")
    here = Path(__file__).resolve().parent
    output = here.parent / "build/desktop-shutter-hw-714"
    output.mkdir(parents=True, exist_ok=True)
    load_mod_file(str(here / "photo_sdk/desktop_shutter.py"), {
        "exe": r"E:\SteamLibrary\steamapps\common\No Man's Sky\Binaries\NMS.exe",
        "start_exe": False,
        "start_paused": False,
        "interactive_console": False,
        "internal_mod_dir": None,
        "gui": {"shown": False},
        "logging": {"shown": False, "log_level": "info", "log_dir": str(output)},
    })
