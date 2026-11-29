"""Build local 7.14 Steam Frame photo-mode experiments from the installed game."""
import argparse
from copy import deepcopy
from hashlib import sha256
from pathlib import Path
import shutil
import subprocess
import tempfile
import xml.etree.ElementTree as ET
from zipfile import ZIP_DEFLATED, ZipFile


GAME_HASH = "092236962ee050e419424699b5c343a0173f7773d5ad0866b7ec366d334c07d4"
ACTION = "metadata/input/gcactionsets.mbin"
INFO = "metadata/input/gcinputactioninfo.mbin"
CAMERA = "gccameraglobals.global.mbin"
DEBUG = "gcdebugoptions.global.mbin"
INPUT = "NMSARC.MetadataEtc.pak"
GLOBALS = "NMSARC.globals.pak"
ROLL = "PhotoMode_CameraRollLeft"
PAUSE = "PhotoMode_PauseApplication"


def one(parent, path):
    found = parent.findall(path)
    if len(found) != 1:
        raise ValueError(f"Expected one match for {path}, got {len(found)}")
    return found[0]


def change(node, before, after):
    if node.get("value") != before:
        raise ValueError(f"Unexpected stock {node.attrib}, expected {before}")
    node.set("value", after)


def vr_pause_slot(root):
    sets = root.findall("./Property/Property")
    camera_set, = (s for s in sets if s.find(
        "./Property[@name='Type']/Property[@value='PhotoModeMvCam']") is not None)
    actions = one(camera_set, "./Property[@name='Actions']")
    roll, = (a for a in actions if a.find(
        f"./Property[@name='Action']/Property[@value='{ROLL}']") is not None)
    pause = deepcopy(roll)
    status = "./Property[@name='Status']/Property[@name='ActionUseType']"
    change(one(roll, status), "Active", "ActiveNonVR")
    change(one(pause, status), "Active", "ActiveVR")
    change(one(pause, "./Property[@name='Action']/Property"), ROLL, PAUSE)
    pause.set("_index", str(len(actions)))
    actions.append(pause)


def vr_pause_external_id(root):
    action = one(root, f"./Property[@name='ActionMap']/Property[@name='{PAUSE}']")
    change(one(action, "./Property[@name='ExternalId']"), "", "alt_left")


def camera_offset(root):
    change(one(root, "./Property[@name='PhotoModeVRFPOffset']/Property[@name='X']"),
           "1.000000", "3.000000")


def desktop_reference_offset(root):
    follow = one(root, "./Property[@name='CharacterUnarmedCam']")
    change(one(follow, "./Property[@name='OffsetX']"), "0.800000", "-0.800000")


def upload_size(root):
    for axis, old, new in [("Width", "640", "1920"), ("Height", "360", "1080")]:
        change(one(root, f"./Property[@name='ScreenshotForUpload{axis}']"), old, new)


def load_last_test_slot(root):
    change(one(root, "./Property[@name='BootDirectlyIntoLastSave']"), "false", "true")
    change(one(root, "./Property[@name='SkipIntro']"), "false", "true")


def compile_probe(temp, archives, tools, bank, relative, edit):
    # Each file has its own directory because hgpaktool emits sidecar lists.
    stock = temp / Path(relative).stem
    stock.mkdir()
    subprocess.run([tools / "hgpaktool.exe", "-q", "-U", "-f", relative, "-O",
                    stock, archives / bank], cwd=stock, check=True)
    original = stock / relative
    compiler = tools / "MBINCompiler.exe"

    def convert(source):
        subprocess.run([compiler, "convert", source], cwd=stock, check=True,
                       stdout=subprocess.DEVNULL)

    convert(original)
    document = ET.parse(original.with_suffix(".MXML"))
    edit(document.getroot())
    edited = stock / "edited"
    edited.mkdir()
    source = edited / original.with_suffix(".MXML").name
    document.write(source, encoding="utf-8", xml_declaration=True)
    convert(source)
    binary = source.with_suffix(".MBIN")
    verify = stock / "verify"
    verify.mkdir()
    copy = verify / binary.name
    shutil.copyfile(binary, copy)
    convert(copy)
    def canonical(element):
        return ET.canonicalize(ET.tostring(element, encoding="unicode"), strip_text=True)
    if canonical(document.getroot()) != canonical(ET.parse(copy.with_suffix(".MXML")).getroot()):
        raise ValueError(f"Round-trip mismatch for {relative}")
    return binary


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--game", type=Path, required=True)
    parser.add_argument("--tools", type=Path, required=True,
                        help="Directory containing HGPAKtool 1.1.3 and MBINCompiler 7.14.0-pre1")
    parser.add_argument("--output", type=Path, default=Path("dist"))
    parser.add_argument("--desktop-reference", action="store_true",
                        help="Build only the on-foot camera offset reference for desktop photographs.")
    parser.add_argument("--vr-test-boot", action="store_true",
                        help="Build only the last-slot boot fixture for an isolated test save")
    args = parser.parse_args()
    with (args.game / "Binaries/NMS.exe").open("rb") as game:
        from hashlib import file_digest
        if file_digest(game, "sha256").hexdigest() != GAME_HASH:
            raise ValueError("This prototype targets Steam build 26540391 only.")
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    packages = {
        "NMSVR_PauseInput_714": [(INPUT, ACTION, vr_pause_slot), (INPUT, INFO, vr_pause_external_id)],
        "NMSVR_CameraOffset_714": [(GLOBALS, CAMERA, camera_offset)],
        "NMSVR_UploadSize_714": [(GLOBALS, DEBUG, upload_size)],
    }
    if args.desktop_reference:
        packages = {"NMS_DesktopCameraRef_714": [(GLOBALS, CAMERA, desktop_reference_offset)]}
    if args.vr_test_boot:
        packages = {"NMSVR_TestBoot_714": [(GLOBALS, DEBUG, load_last_test_slot)]}
    with tempfile.TemporaryDirectory(dir=output) as work:
        temp = Path(work)
        for name, entries in packages.items():
            archive = temp / (name + ".zip")
            with ZipFile(archive, "w", compression=ZIP_DEFLATED) as bundle:
                for bank, path, edit in entries:
                    binary = compile_probe(temp, args.game.resolve() / "GAMEDATA/PCBANKS",
                                           args.tools.resolve(), bank, path, edit)
                    bundle.write(binary, f"{name}/{path.upper()}")
            with ZipFile(archive) as bundle:
                if bundle.testzip() is not None:
                    raise ValueError(f"Archive verification failed: {name}")
        for name in packages:
            archive = temp / (name + ".zip")
            archive.replace(output / archive.name)
            print(f"{archive.name}  {sha256((output / archive.name).read_bytes()).hexdigest()}")


if __name__ == "__main__":
    main()
