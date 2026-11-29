"""Build a separate single-view scene pipeline at the requested shutter dimensions."""
from contextlib import contextmanager
from copy import deepcopy
from pathlib import Path
import re
from tempfile import TemporaryDirectory
from xml.etree import ElementTree as ET

from vr_photo.photo_scene import BASE_SIZE, BASE_THUMBNAIL, resource_name


DISABLED_STAGE = "PhotoFoveatedDisabled"
WATER_DIAGNOSTIC = Path(__file__).with_name("water_diagnostic.enabled")


def prepare_shutter_sky(root):
    # Desktop's MeshWaterMask initializes the exclusion distance even on dry
    # land. VR gates the entire stage body on the deferred water renderer.
    # Seed a fresh shutter target before water draws. If there are exclusion
    # meshes, the native stage subsequently writes their actual distances.
    water_mask = root.find(".//Stage[@id='MeshWaterMask']")
    opaque = root.find(".//Stage[@id='Attributes']")
    if water_mask is None or opaque is None:
        raise ValueError("Missing stock opaque or water mask stage")
    neutral = None
    for i, cmd in enumerate(water_mask):
        if cmd.tag == "BeginTarget" and cmd.attrib == {"target": "DEPTH_EXCLUSION_VOLUMES"}:
            block = list(water_mask)[i:i + 4]
            if ([item.tag for item in block] == ["BeginTarget", "ColourMask", "ClearTarget", "EndTarget"]
                    and block[2].get("col_R") == "1.0" and block[2].get("colBuf0") == "true"):
                neutral = block
                break
    if neutral is None or opaque[-1].tag != "EndTarget":
        raise ValueError("Unexpected stock cloud exclusion initialization")
    opaque.extend(deepcopy(neutral))

    # The sized scene has private depth buffers. On the stock path all three
    # depth draws are inside the deferred-water condition. Supply ordinary
    # scene depth when that condition is false, then downsample in either case.
    depth = root.find(".//Stage[@id='MeshWaterDepthCopyFrontForVolumetrics']")
    clouds = root.find(".//Stage[@id='CloudsForWorldsAsync']")
    if depth is None or clouds is None:
        raise ValueError("Missing stock sky inputs")
    commands = list(depth)
    targets = [(i, cmd.get("target")) for i, cmd in enumerate(commands) if cmd.tag == "BeginTarget"]
    if ([name for _, name in targets] != ["DEPTH_WATER_LINEAR", "DEPTH_WATER_LINEAR", "DEPTH_WATER_DOWN"]
            or commands[0].get("source") != "WaterRenderer_MeshedDeferred"
            or depth[-1].tag != "EndIf"):
        raise ValueError("Unexpected stock water depth branches")
    ordinary, down = targets[1][0], targets[2][0]
    if commands[ordinary - 1].tag != "Else" or commands[down - 1].tag != "EndIf":
        raise ValueError("Expected the dry depth fallback")
    depth[:] = (commands[:down] + [ET.Element("Else")]
                + [deepcopy(cmd) for cmd in commands[ordinary:down - 1]]
                + [commands[-1]] + commands[down:-1])
    for draw in depth.findall("DrawQuadMT"):
        draw.attrib.pop("compute", None)

    # A shutter may be the first view drawn with this resource or may face a
    # different direction from the last shutter. Bootstrap the stock temporal
    # resolve from this view's MRT colour, keeping its depth and blur passes.
    swap, = clouds.findall("SwapTargets")
    history, = clouds.findall("BindBuffer[@frameIdx='prev']")
    resolve, = clouds.findall("DrawQuad[@context='CLOUDS_TEMPORAL']")
    if (swap.get("targetA"), swap.get("targetB"), history.get("sampler"),
            history.get("sourceRT")) != ("CLOUDS_FINAL", "CLOUDS_HISTORY", "gBuffer2Map", "CLOUDS_HISTORY"):
        raise ValueError("Unexpected stock cloud history inputs")
    if list(clouds).index(history) >= list(clouds).index(resolve):
        raise ValueError("Cloud history must be bound before the temporal resolve")
    clouds.remove(swap)
    history.set("sourceRT", "CLOUDS_COLOUR")
    del history.attrib["frameIdx"]
    clouds.insert(1, ET.Element("SyncGraphicsToCompute", compute="async"))
    clouds.insert(len(clouds) - 1, ET.Element("SyncComputeToGraphics", compute="async"))


def make_pipeline(source, width, height, *, water_diagnostic=False):
    if min(width, height) < 1 or max(width, height) > 8192 or width * height > 16_777_216:
        raise ValueError("Invalid camera target dimensions")
    root = ET.fromstring(source)
    targets = root.findall(".//RenderTarget")
    if not targets or root.find(".//Stage[@id='PhotoCleanCapture']") is None:
        raise ValueError("Expected the shutter-enabled VR pipeline")
    for target in targets:
        if "width" in target.attrib or "height" in target.attrib:
            continue
        # Fixed-size shadows, LUTs and volume textures keep their authored sizes.
        # Fractional targets keep their own scale factors relative to this base.
        target.set("width", str(width))
        target.set("height", str(height))
        target.set("resScaling", "false")
        target.set("applyDrs", "false")
        target.attrib.pop("crossPipeShareId", None)
        if target.get("depthBufUsesBB") == "true":
            target.set("depthBufUsesBB", "false")
    for stage in root.iter("Stage"):
        for command in list(stage):
            if command.tag == "UpdateFoveatedRendering":
                stage.remove(command)
            # These attributes select the VR shading-rate image and its
            # distortion mapping. The FidelityFX passes are separate commands.
            for key, value in (("ShadingRate", "Image"), ("vrsImageAutoVR", "true"), ("fsrMode", "distort")):
                if command.get(key) == value:
                    del command.attrib[key]
            for key in ("conditionType", "type"):
                if command.get(key) == "foveated":
                    command.set(key, "stage")
                    command.set("id", DISABLED_STAGE)
    ET.SubElement(root.find("CommandQueue"), "Stage", id=DISABLED_STAGE, enabled="false")
    prepare_shutter_sky(root)
    if water_diagnostic:
        from vr_photo.photo_water_diagnostic import instrument

        instrument(root, width, height)
    return ET.tostring(root, encoding="utf-8")


def clear_previous_scene(folder):
    # An interrupted Steam launch can leave the generated scene beside its
    # source. Verify the full generated file before removing it.
    for path in (folder / "PIPELINES").glob("NMSVR_PHOTO_*X*.BIN"):
        matched = re.fullmatch(r"NMSVR_PHOTO_(\d+)X(\d+)\.BIN", path.name)
        if not matched:
            continue
        source = path.with_name("PIPELINEDEFERREDVR.BIN").read_bytes()
        size = tuple(map(int, matched.groups()))
        content = path.read_bytes()
        if content != make_pipeline(source, *size) and (
                not WATER_DIAGNOSTIC.is_file() or content != make_pipeline(source, *size, water_diagnostic=True)):
            raise ValueError(f"Unexpected contents in {path}")
        path.unlink()
    base = folder / BASE_THUMBNAIL
    if base.exists():
        if base.read_bytes() != base_thumbnail_pipeline(base.with_name("PIPELINEDEFERREDVR.BIN").read_bytes()):
            raise ValueError(f"Unexpected contents in {base}")
        base.unlink()


def base_thumbnail_pipeline(source):
    root = ET.fromstring(make_pipeline(source, *BASE_SIZE))
    # Preserve the VR scene's colour transform. Native base previews keep
    # alpha, unlike the photo JPEG. Seed opaque alpha before the RGB resolve.
    combine = root.find(".//Stage[@id='Combine']")
    discards = combine.findall("DiscardTargetContents")
    if len(discards) != 3 or any(c.attrib != {"colBuf0": "true"} for c in discards):
        raise ValueError("Unexpected base thumbnail output branches")
    for discard in discards:
        at = list(combine).index(discard)
        combine[at:at + 1] = [
            ET.Element("ClearTarget", depthBuf="false", colBuf0="true", col_R="0.0",
                       col_G="0.0", col_B="0.0", col_A="1.0"),
            ET.Element("ColourMask", channels="RGB"),
        ]
    combine.append(ET.Element("ColourMask", channels="RGBA"))
    return ET.tostring(root, encoding="utf-8")


@contextmanager
def sized_scene(folder, settings):
    path = folder / resource_name(settings.width, settings.height)
    source = path.with_name("PIPELINEDEFERREDVR.BIN").read_bytes()
    content = make_pipeline(source, settings.width, settings.height,
                            water_diagnostic=WATER_DIAGNOSTIC.is_file())
    with publish_scene(folder, path, content), publish_scene(
            folder, folder / BASE_THUMBNAIL, base_thumbnail_pipeline(source)):
        yield


@contextmanager
def publish_scene(folder, path, content):
    with TemporaryDirectory(dir=folder.parent.parent) as temp:
        staged = Path(temp) / path.name
        staged.write_bytes(content)
        staged.rename(path)
    try:
        yield
    finally:
        if path.read_bytes() != content:
            raise ValueError(f"Generated photo scene changed while running: {path}")
        path.unlink()
