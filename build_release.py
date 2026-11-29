"""Build the Windows distribution ZIP without requiring a game installation."""
import argparse
from hashlib import sha256
import os
from pathlib import Path
import subprocess
import sys
import sysconfig
from tempfile import TemporaryDirectory
from urllib.request import urlopen
from zipfile import ZipFile

from research.photo_environment import PYTHON_REQUIREMENT, ensure_environment, headless_pymhf, supported_python


ROOT = Path(__file__).resolve().parent
BUILD = ROOT / "build"
OPENVR_URL = "https://raw.githubusercontent.com/ValveSoftware/openvr/v2.15.6/headers/openvr.h"
OPENVR_SHA256 = "1e6ed57199896cc1f7c5484e50fa18955e97be15be690beb28d998c877ead7fd"
PYTHON_RUNTIME = "python-3.13.17-embed-amd64.zip"
PYTHON_RUNTIME_URL = f"https://www.python.org/ftp/python/3.13.17/{PYTHON_RUNTIME}"
PYTHON_RUNTIME_SHA256 = "9e35319bffedab8b36ad44d8f377cb4f1733bcec257a0b6d04d94f01486ddb38"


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


def package_dll(packager):
    cached = BUILD / PYTHON_RUNTIME
    if cached.is_file():
        data = cached.read_bytes()
    else:
        with urlopen(PYTHON_RUNTIME_URL, timeout=60) as response:
            data = response.read(16 * 1024 * 1024)
    if sha256(data).hexdigest() != PYTHON_RUNTIME_SHA256:
        raise ValueError("The Python archive does not match the pinned Windows embeddable package.")
    if not cached.is_file():
        cached.write_bytes(data)
    with TemporaryDirectory(dir=BUILD) as temp:
        runtime = Path(temp) / "runtime"
        with ZipFile(cached) as archive:
            archive.extractall(runtime)
        site = runtime / "Lib/site-packages"
        subprocess.run([sys.executable, "-m", "pip", "--disable-pip-version-check", "install", "--only-binary=:all:",
                        "--target", site, "-r", ROOT / "requirements.txt"], cwd=ROOT, check=True)
        headless_pymhf(runtime)
        (runtime / "python313._pth").write_text(
            "python313.zip\n.\n..\n../vr_photo\nLib/site-packages\nimport site\n", encoding="ascii")
        subprocess.run([*packager, "--dll-runtime", runtime], cwd=ROOT, check=True)


def build(openvr, edition):
    BUILD.mkdir(exist_ok=True)
    env = os.environ.copy()
    env["NMS_VR_VCVARS"] = str(vcvars64())
    env["NMS_VR_OPENVR_INCLUDE"] = str(openvr_include(openvr))
    minhook = Path(sysconfig.get_path("purelib"))
    if not all((minhook / path).is_file() for path in ("include/MinHook.h", "lib/minhook.x64.lib")):
        raise ValueError("The cyminhook 0.1.6 Windows wheel is missing its native headers or library.")
    env["NMS_VR_MINHOOK"] = str(minhook)
    env.pop("VCToolsInstallDir", None)
    scripts = ["build_photo_button.cmd", "build_photo_frame.cmd", "build_vr_chest_armour.cmd"]
    if edition in ("dll", "all"):
        scripts.append("build_photo_proxy.cmd")
    for script in scripts:
        subprocess.run(["cmd.exe", "/d", "/c", str(Path("native") / script)], cwd=ROOT, env=env, check=True)
    packager = [sys.executable, ROOT / "research/package_vr_photo.py", "--portable"]
    if edition in ("launcher", "all"):
        subprocess.run(packager, cwd=ROOT, check=True)
    if edition in ("dll", "all"):
        package_dll(packager)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--openvr-include", type=Path, help="Reuse an existing OpenVR 2.15.6 include folder.")
    parser.add_argument("--edition", choices=("launcher", "dll", "all"), default="launcher",
                        help="Select the launcher ZIP, the DLL ZIP, or both (default: launcher).")
    args = parser.parse_args()
    if not supported_python():
        parser.error(f"Run this build using {PYTHON_REQUIREMENT}.")
    try:
        if sys.prefix == sys.base_prefix:
            python = ensure_environment(ROOT)
            subprocess.run([python, Path(__file__).resolve(), *sys.argv[1:]], check=True)
        else:
            build(args.openvr_include, args.edition)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"Build failed: {error}\n")


if __name__ == "__main__":
    main()
