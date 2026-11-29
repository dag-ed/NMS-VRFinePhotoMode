"""Encode three sky-pass luminance snapshots into a single shutter readback."""
from xml.etree import ElementTree as ET


# VOLUME attachment 0 aliases SCATTER in the PC pipeline.
SAMPLES = (
    ("VolumetricsForWorlds", "VOLUME", "PHOTO_ATMOS", "R"),
    ("CloudsForWorlds", "SCATTER", "PHOTO_CLOUD", "G"),
    ("VolumetricsUPS", "HDRBUF_0", "PHOTO_SKY_HDR", "B"),
)


def blit(parent, source, channels, context):
    ET.SubElement(parent, "ColourMask", channels=channels)
    ET.SubElement(parent, "BindBuffer", sampler="gBufferMap", sourceRT=source, bufIndex="0")
    ET.SubElement(parent, "SetContext", zwrite="false", colourWrite="true", cullMode="none",
                  blendMode="replace", depthTest="always", stencilMode="disabled", alphaToCoverage="false")
    ET.SubElement(parent, "DrawQuadMT", material="materials/PostProcess.material.mbin", context=context)
    ET.SubElement(parent, "UnbindBuffers")


def instrument(scene, width, height):
    setup = scene.find("Setup")
    stages = {s.get("id"): s for s in scene.iter("Stage")}
    combine = stages["Combine"]
    photo = next(c for c in combine if c.get("context") == "NMSPHOTO_VR")
    if combine[list(combine).index(photo) + 1].tag != "EndIf":
        raise ValueError("Unexpected shutter branch in Combine")
    prep, overlay = ET.Element("commands"), ET.Element("commands")
    ET.SubElement(prep, "If", conditionType="stage", id="PhotoCleanCapture", enabled="true")
    ET.SubElement(overlay, "UnbindBuffers")
    for stage, source, target, channel in SAMPLES:
        ET.SubElement(setup, "RenderTarget", id=target, depthBuf="false", numColBufs="1",
                      format="RGBA16F", width=str(max(1, width // 4)), height=str(max(1, height // 4)),
                      numSlices="2", numUniformBuffers="3", resScaling="false", applyDrs="false")
        capture = stages[stage]
        ET.SubElement(capture, "If", conditionType="stage", id="PhotoCleanCapture", enabled="true")
        ET.SubElement(capture, "BeginTarget", target=target)
        blit(capture, source, "RGBA", "COPY_RGB2LUM_LINEAR")
        ET.SubElement(capture, "EndTarget", flushCB="true", flushDB="false")
        ET.SubElement(capture, "EndIf")
        # A disabled stage must never replay the preceding shutter's snapshot.
        ET.SubElement(prep, "If", conditionType="stage", id=stage, enabled="false")
        ET.SubElement(prep, "BeginTarget", target=target)
        ET.SubElement(prep, "ColourMask", channels="RGBA")
        ET.SubElement(prep, "ClearTarget", depthBuf="false", colBuf0="true",
                      col_R="0", col_G="0", col_B="0", col_A="0")
        ET.SubElement(prep, "EndTarget", flushCB="true", flushDB="false")
        ET.SubElement(prep, "EndIf")
        blit(overlay, target, channel, "COPY")
    ET.SubElement(prep, "EndIf")
    ET.SubElement(overlay, "ColourMask", channels="RGBA")
    combine[:0] = list(prep)
    insert = list(combine).index(photo) + 1
    combine[insert:insert] = list(overlay)
