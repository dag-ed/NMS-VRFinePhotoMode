"""Build the Windows distribution ZIP without requiring a game installation."""
import argparse
from hashlib import sha256
import os
from pathlib import Path
import struct
import subprocess
import sys
import sysconfig
from urllib.request import urlopen

from research.photo_environment import ensure_environment


ROOT = Path(__file__).resolve().parent
BUILD = ROOT / "build"
OPENVR_URL = "https://raw.githubusercontent.com/ValveSoftware/openvr/v2.15.6/headers/openvr.h"
OPENVR_SHA256 = "1e6ed57199896cc1f7c5484e50fa18955e97be15be690beb28d998c877ead7fd"


def openvr_include(override):
    folder = override.resolve() if override else BUILD / "openvr"
    header = folder / "openvr.h"
    if override is None and not header.exists():
        with urlopen(OPENVR_URL, timeout=30) as response:
            data = response.read(1024 * 1024)
        if sha256(data).hexdigest() != OPENVR_SHA256:
            raise ValueError("The OpenVR download did not match the pinned SDK header.")
        folder.mkdir(parents=True, exist_ok=True)
        header.write_bytes(data)
    if sha256(header.read_bytes()).hexdigest() != OPENVR_SHA256:
        raise ValueError(f"Expected the verified OpenVR 2.15.6 header in {folder}.")
    return folder


def vcvars64():
    installer = Path(os.environ.get("ProgramFiles(x86)", "C:/Program Files (x86)"))
    vswhere = installer / "Microsoft Visual Studio/Installer/vswhere.exe"
    if vswhere.is_file():
        cmd = [vswhere, "-latest", "-products", "*", "-version", "[17.0,18.0)",
               "-requires", "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
               "-find", r"VC\Auxiliary\Build\vcvars64.bat"]
        for line in subprocess.check_output(cmd, text=True, encoding="utf-8", errors="replace").splitlines():
            if Path(line).is_file():
                return Path(line)
    raise ValueError("Install Visual Studio 2022 Build Tools with the Desktop development with C++ workload.")


def build(openvr):
    BUILD.mkdir(exist_ok=True)
    env = os.environ.copy()
    env["NMS_VR_VCVARS"] = str(vcvars64())
    env["NMS_VR_OPENVR_INCLUDE"] = str(openvr_include(openvr))
    minhook = Path(sysconfig.get_path("purelib"))
    if not all((minhook / path).is_file() for path in ("include/MinHook.h", "lib/minhook.x64.lib")):
        raise ValueError("The cyminhook 0.1.6 Windows wheel is missing its native headers or library.")
    env["NMS_VR_MINHOOK"] = str(minhook)
    env.pop("VCToolsInstallDir", None)
    for script in ("build_photo_button.cmd", "build_photo_frame.cmd", "build_vr_chest_armour.cmd"):
        subprocess.run(["cmd.exe", "/d", "/c", str(Path("native") / script)], cwd=ROOT, env=env, check=True)
    subprocess.run([sys.executable, ROOT / "research/package_vr_photo.py", "--portable"], cwd=ROOT, check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--openvr-include", type=Path, help="Reuse an existing OpenVR 2.15.6 include folder.")
    args = parser.parse_args()
    if sys.platform != "win32" or sys.version_info[:2] != (3, 11) or struct.calcsize("P") != 8:
        parser.error("Run this build using 64-bit Windows Python 3.11.")
    try:
        if sys.prefix == sys.base_prefix:
            python = ensure_environment(ROOT)
            subprocess.run([python, Path(__file__).resolve(), *sys.argv[1:]], check=True)
        else:
            build(args.openvr_include)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"Build failed: {error}\n")


if __name__ == "__main__":
    main()
