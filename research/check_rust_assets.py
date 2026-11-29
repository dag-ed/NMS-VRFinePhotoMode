"""Compare generated Rust photo assets with the current Python implementation."""
import argparse
from pathlib import Path
from xml.etree import ElementTree as ET

from PIL import Image

from build_sized_photo_pipeline import base_thumbnail_pipeline, make_pipeline
from vr_photo.photo_scene import BASE_THUMBNAIL, resource_name


def xml_structure(element):
    return element.tag, element.attrib, (element.text or "").strip(), [
        (xml_structure(child), (child.tail or "").strip()) for child in element
    ]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("generated", type=Path)
    parser.add_argument("reference", type=Path)
    parser.add_argument("glyphs", type=Path)
    parser.add_argument("width", type=int)
    parser.add_argument("height", type=int)
    parser.add_argument("--generated-glyphs", type=Path)
    args = parser.parse_args()
    stock = (args.reference / "PIPELINES/PIPELINEDEFERREDVR.BIN").read_bytes()
    reference_files = {path.relative_to(args.reference) for path in args.reference.rglob("*") if path.is_file()}
    if len(reference_files) != 7:
        raise ValueError("Expected the seven outputs of build_stock_photo_effects.py")
    for path in reference_files:
        assert (args.generated / path).read_bytes() == (args.reference / path).read_bytes(), path
    for path, expected in (
        (resource_name(args.width, args.height), make_pipeline(stock, args.width, args.height)),
        (BASE_THUMBNAIL, base_thumbnail_pipeline(stock)),
    ):
        assert xml_structure(ET.parse(args.generated / path).getroot()) == xml_structure(ET.fromstring(expected)), path
    glyphs = args.generated_glyphs or args.generated / "vr_photo/assets"
    with Image.open(glyphs / "portals.png") as actual, Image.open(args.glyphs / "portals.png") as expected:
        assert (actual.mode, actual.size, actual.tobytes()) == (expected.mode, expected.size, expected.tobytes())
    for name in ("gamefont.ttf", "japanesefont.ttf", "koreanfont.ttf"):
        assert (glyphs / name).read_bytes() == (args.glyphs / name).read_bytes(), name
    print("Matched seven binary assets, two XML trees, atlas pixels and three fonts.")


if __name__ == "__main__":
    main()
