"""Run the existing photo profile for the VR process that loaded our DLL."""
from contextlib import redirect_stderr, redirect_stdout
from datetime import datetime
from pathlib import Path
import runpy
import sys
import traceback

from vr_photo.photo_core import photo_resolution
from vr_photo.photo_scene import BASE_THUMBNAIL, resource_name


def main(pid, executable):
    root = Path(__file__).resolve().parent
    logs = root / "vr_photo/logs"
    logs.mkdir(exist_ok=True)
    with (logs / "dll-launch.log").open("a", encoding="utf-8", buffering=1) as log:
        with redirect_stdout(log), redirect_stderr(log):
            try:
                game = Path(executable).resolve(strict=True)
                print(f"{datetime.now().isoformat(timespec='seconds')} DLL bootstrap, PID {pid}, Python {sys.version.split()[0]}")
                size = (root / "dll-photo-size.txt").read_text(encoding="ascii").strip()
                width, height = photo_resolution(*map(int, size.split("x")))
                mods = game.parent.parent / "GAMEDATA/MODS"
                if (mods / "NMSVR_PhotoStockEffects_186686").exists():
                    raise ValueError("The launcher edition is active. Use only one photo mod installation.")
                renderer = mods / root.name
                if not all((renderer / name).is_file() for name in (resource_name(width, height), BASE_THUMBNAIL)):
                    raise ValueError("The prepared renderer is missing. Run this package's Install.cmd.")
                launcher = root / "vr_photo/launch.py"
                sys.argv = [str(launcher), "--game", str(game), "--stock-effects", "--expected-pid", pid]
                runpy.run_path(str(launcher), run_name="__main__")
            except Exception:
                traceback.print_exc()
                return 1
    return 0


if __name__ == "__main__":
    sys.exit(main(*sys.argv[1:]))
