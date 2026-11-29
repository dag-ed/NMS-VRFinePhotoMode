"""Capture the water mask and reverse-Z depth using the stock shutter readback."""
import ctypes as C
import logging
from pathlib import Path
from struct import Struct
from tempfile import NamedTemporaryFile
from xml.etree import ElementTree as ET


log = logging.getLogger("NMS.VRPhoto")
TARGET = "PHOTO_WATER_DIAGNOSTIC"
SIGNATURE = 0.625
RGBA16F = Struct("<4e")
WATER_STAGES = (b"MeshWaterComputeDispatch", b"MeshWaterMask", b"MeshWaterStencil",
                b"MeshWaterPostProcessAbove", b"MeshWaterPostProcessBelow")


def only_photo(parent):
    ET.SubElement(parent, "If", conditionType="stage", id="PhotoCleanCapture", enabled="true")


def copy_buffer(parent, source, channels, *, depth=False):
    ET.SubElement(parent, "ColourMask", channels=channels)
    ET.SubElement(parent, "BindBuffer", sampler="gBufferMap", sourceRT=source,
                  bufIndex="32" if depth else "0", shadowCompare="false")
    ET.SubElement(parent, "SetContext", zwrite="false", colourWrite="true", cullMode="none",
                  blendMode="replace", depthTest="always", stencilMode="disabled", alphaToCoverage="false")
    ET.SubElement(parent, "DrawQuadMT", material="materials/PostProcess.material.mbin",
                  context="COPY_R_TO_ARGB" if depth else "COPY")
    ET.SubElement(parent, "UnbindBuffers")


def instrument(root, width, height):
    """Snapshot after mask generation, before later passes can reuse its attachments."""
    setup = root.find("Setup")
    attributes = root.find(".//Stage[@id='Attributes']")
    mask = root.find(".//Stage[@id='MeshWaterMask']")
    combine = root.find(".//Stage[@id='Combine']")
    if any(stage is None for stage in (setup, attributes, mask, combine)):
        raise ValueError("Missing stock water diagnostic stages")
    photo, = (c for c in combine if c.get("context") == "NMSPHOTO_VR")
    after_photo = list(combine).index(photo) + 1
    if combine[after_photo].tag != "EndIf" or mask[-1].tag != "EndIf":
        raise ValueError("Unexpected stock water or Combine branch")

    ET.SubElement(setup, "RenderTarget", id=TARGET, depthBuf="false", numColBufs="1",
                  format="RGBA16F", width=str(width), height=str(height), numSlices="2",
                  numUniformBuffers="3", resScaling="false", applyDrs="false", pointSampleColBuf0="true")
    only_photo(attributes)
    ET.SubElement(attributes, "BeginTarget", target=TARGET)
    ET.SubElement(attributes, "ColourMask", channels="RGBA")
    # Negative RGB means the gated writer never ran. Alpha identifies this
    # diagnostic independently of the water values and survives as half float.
    ET.SubElement(attributes, "ClearTarget", depthBuf="false", colBuf0="true",
                  col_R="-1.0", col_G="-1.0", col_B="-1.0", col_A=str(SIGNATURE))
    ET.SubElement(attributes, "EndTarget", flushCB="true", flushDB="false")
    ET.SubElement(attributes, "EndIf")

    capture = ET.Element("commands")
    only_photo(capture)
    # Insert inside the stock deferred/wet branch, after its final mask write.
    ET.SubElement(capture, "BeginTarget", target=TARGET)
    copy_buffer(capture, "WATER_MASK", "RG")
    copy_buffer(capture, "DEPTH_WATER", "B", depth=True)
    ET.SubElement(capture, "ColourMask", channels="RGBA")
    ET.SubElement(capture, "EndTarget", flushCB="true", flushDB="false")
    ET.SubElement(capture, "EndIf")
    dry = [i for i, c in enumerate(mask) if c.tag == "Else"]
    if len(dry) != 1 or mask[dry[0] - 1].tag != "EndTarget":
        raise ValueError("Unexpected wet-water branch")
    mask[dry[0]:dry[0]] = list(capture)

    overlay = ET.Element("commands")
    ET.SubElement(overlay, "UnbindBuffers")
    copy_buffer(overlay, TARGET, "RGBA")
    combine[after_photo:after_photo] = list(overlay)


def read_state(mod, pipeline):
    from stock_effects_base import ENABLED, INTEGER_VALUE, STAGES, VARIABLES, WATER_VARIABLES

    if not pipeline:
        return None
    state = {}
    for name in WATER_VARIABLES:
        index = mod.find_variable(None, pipeline, name)
        state[name.decode()] = mod.get_stage(pipeline, VARIABLES, index, INTEGER_VALUE) if index >= 0 else None
    for name in WATER_STAGES:
        index = mod.find_stage(None, pipeline, name)
        state[name.decode()] = mod.get_stage(pipeline, STAGES, index, ENABLED) if index >= 0 else None
    return state


def capture_readback(mod, trace, data, width, height, logs):
    # Do not inspect arbitrary readbacks or label a fallback photo as diagnostic.
    points = [(width * x // 8, height * y // 8) for y in (1, 2, 4, 6, 7) for x in (1, 3, 5, 7)]
    samples = [(x, y, mod.read_photo_pixel(data, width, x, y)) for x, y in points]
    matched = [(x, y, rgba[:3]) for x, y, rgba in samples if rgba and rgba[3] == SIGNATURE]
    if len(matched) < len(points) // 2:
        log.warning("Water diagnostic shutter %s: missing GPU readback signature (%d/%d)",
                    trace.ticket, len(matched), len(points))
        return
    pixels = (C.c_ubyte * (width * height * RGBA16F.size))()
    if not mod.read_field(data, pixels):
        log.warning("Water diagnostic shutter %s: could not read the diagnostic image", trace.ticket)
        return
    with NamedTemporaryFile(prefix=f"water-{trace.ticket}-{width}x{height}-", suffix=".rgba16f",
                            dir=logs, delete=False) as output:
        output.write(pixels)
    log.info("Water diagnostic shutter %s: %s, samples (x,y,(mask R, mask G, reverse-Z depth)) = %s",
             trace.ticket, Path(output.name).name, matched)
