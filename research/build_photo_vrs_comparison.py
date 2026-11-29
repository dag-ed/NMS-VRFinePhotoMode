"""Build the comparison payload in the workspace. Run with the photo SDK Python."""
from collections import Counter
from hashlib import sha256
from pathlib import Path
import re
from tempfile import TemporaryDirectory
from xml.etree import ElementTree as ET

from build_stock_photo_effects import PIPELINE
from start_steam_photo import STOCK_EFFECTS, trial_assets


BUILD = Path(__file__).resolve().parents[1] / "build"
SOURCE = BUILD / "stock-effects-mod-186686"
OUTPUT = BUILD / "photo-scene-vrs-comparison"
PHOTO = b'<If conditionType="stage" id="PhotoCleanCapture" enabled="true" />'
UI = {"UI", "NonSimulationUI"}
ATTRIBUTES = {"BeginTarget": ("vrsImageAutoVR", "true"), "SetContext": ("ShadingRate", "Image")}


def without_scene_vrs(data):
    # Keep fsrMode and the image layout/resolve paired. Change only the
    # explicit request for the VR shading-rate image in world rendering.
    def stage(match):
        if match[1].decode("ascii") in UI:
            return match[0]

        def command(cmd):
            name, value = ATTRIBUTES[cmd[1].decode("ascii")]
            field = f' {name}="{value}"'.encode("ascii")
            if field not in cmd[0]:
                return cmd[0]
            return b'\n'.join((PHOTO, cmd[0].replace(field, b""), b'<Else />', cmd[0], b'<EndIf />'))

        return re.sub(rb'<(BeginTarget|SetContext)\b[^>]*?/>', command, match[0])

    return re.sub(rb'<Stage id="([^"]+)"[^>]*>.*?</Stage>', stage, data, flags=re.S)


def verify_commands(original, candidate):
    """Walk both streams, including existing conditions. Only allow the intended substitutions."""
    before, after = ET.fromstring(original), ET.fromstring(candidate)
    def signature(element):
        return (element.tag, element.attrib, (element.text or "").strip(),
                [signature(child) for child in element])

    counts = Counter()
    for stock, test in zip(before.iter("Stage"), after.iter("Stage"), strict=True):
        index = 0
        for cmd in stock:
            field, value = ATTRIBUTES.get(cmd.tag, (None, None))
            if stock.get("id") not in UI and field and cmd.get(field) == value:
                gate, photo, alternative, normal, end = test[index:index + 5]
                expected = dict(cmd.attrib)
                del expected[field]
                if ([signature(e) for e in (gate, alternative, end)] !=
                        [signature(ET.fromstring(e)) for e in (PHOTO, b"<Else />", b"<EndIf />")]
                        or signature(photo) != (cmd.tag, expected, "", [])
                        or signature(normal) != signature(cmd)):
                    raise ValueError(f"Unexpected VRS branch in {stock.get('id')}")
                # Collapse to the original command for a full-tree comparison.
                for e in (gate, photo, alternative, end):
                    test.remove(e)
                counts[cmd.tag] += 1
            index += 1
    if counts != {"BeginTarget": 20, "SetContext": 42} or signature(before) != signature(after):
        raise ValueError(f"Unexpected pipeline differences: {counts}")
    return counts


def build():
    assets = trial_assets(STOCK_EFFECTS)
    with TemporaryDirectory(dir=BUILD) as tmp:
        package = Path(tmp) / "package"
        for rel, expected in assets.items():
            data = (SOURCE / rel).read_bytes()
            if sha256(data).hexdigest() != expected:
                raise ValueError(f"Production asset changed: {rel}")
            if rel == PIPELINE:
                candidate = without_scene_vrs(data)
                counts = verify_commands(data, candidate)
                data = candidate
            dest = package / rel
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_bytes(data)
        if OUTPUT.exists():
            files = {p.relative_to(OUTPUT) for p in OUTPUT.rglob("*") if p.is_file()}
            if files != assets.keys() or any((package / p).read_bytes() != (OUTPUT / p).read_bytes() for p in files):
                raise ValueError(f"Different comparison already exists in {OUTPUT}")
        else:
            package.rename(OUTPUT)
    print(f"{OUTPUT} ({counts['BeginTarget']} targets, {counts['SetContext']} contexts)")


if __name__ == "__main__":
    build()
