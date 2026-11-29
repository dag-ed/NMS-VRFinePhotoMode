"""Build the shutter-selectable stock renderer assets for Steam build 26918301."""
from hashlib import sha256
from pathlib import Path
import re
import struct
import subprocess
import sys
import tempfile

from build_combine_comparison import replace_once


PIPELINE = Path("PIPELINES/PIPELINEDEFERREDVR.BIN")
UI = Path("SHADERS/UI.SHADER.BIN")
SPV = Path("SHADERS/CODE/BIN/PC")
STOCK = {
    PIPELINE: "34096094c4a1343d36725a014c51513b430562dc7b5e720973d7514730b5306d",
    UI: "9f7b4dcc81364332754c6cafcd1b7d455a512935f395b0a214fae8a9a0bcc8ba",
    SPV / "UI_VERT_SCREENEFFECT_VR_0.SPV": "5111457c063dd643790483d22c8332a575c14ecadefd242fc10ceed28671283f",
    SPV / "UI_FRAG_SCREENEFFECT_VR_0.SPV": "ba92e1fe56e04c4e126e1f635801bfd62a5af04e9b8de667a4337323400d059c",
    SPV / "UI_COMP_SCREENEFFECT_VR_0.SPV": "5ad38a8beb509ee1699419518ef5c4f9f255149f9850ced0a7577de38cdc0157",
}


def camera_pipeline(data):
    ordinary = b'<If conditionType="stage" id="PhotoCleanCapture" enabled="false" />'
    def guard(match):
        return ordinary + b'\n        ' + match[0] + b'\n      <EndIf />'
    data, count = re.subn(rb'<DrawHiddenAreaMesh\b[^>]*?/>', guard, data)
    draw = re.findall(rb'<DrawQuadMT [^>]*context="SCREENEFFECT_VR"[^>]*/>', data)
    if count != 3 or len(draw) != 1 or data.count(b'</CommandQueue>') != 1:
        raise ValueError("VR pipeline layout changed")
    alternate = draw[0].replace(b'SCREENEFFECT_VR', b'NMSPHOTO_VR')
    data = data.replace(draw[0], b'\n      '.join((ordinary, draw[0], b'<Else />', alternate, b'<EndIf />')))
    # The non-foveated, native-resolution Combine path tests the stencil
    # previously written into DEPTH. Isolate that test from upstream masking.
    start = data.index(b'<Stage id="Combine">')
    end = data.index(b'</Stage>', start)
    combine = data[start:end]
    stencil = b'stencilMode="maskRead" stencilMask="128" stencilRef="0"'
    contexts = re.findall(rb'<SetContext\b[^>]*?/>', combine)
    masked, = [context for context in contexts if stencil in context]
    photo = masked.replace(stencil, b'stencilMode="disabled"')
    combine = combine.replace(masked, b'\n          '.join((ordinary, masked, b'<Else />', photo, b'<EndIf />')))
    data = data[:start] + combine + data[end:]
    # VR packs both eyes into one fog volume. The stock shutter submits one
    # mono view, so its prepare and integrate dispatches must cover the volume.
    start = data.index(b'<Stage id="VolumetricFog"')
    end = data.index(b'</Stage>', start)
    fog = data[start:end]
    per_eye = rb'(<UpdateVariable id="GroupCountX"\s+operation="set" sourceType="variable" source="FroxelSizeX" />\s*)(<UpdateVariable id="GroupCountX"\s+operation="div" value="2" />)'
    fog, count = re.subn(per_eye, lambda m: m[1] + ordinary + b'\n          ' + m[2] + b'\n        <EndIf />', fog)
    if count != 2:
        raise ValueError("Expected separate per-eye fog prepare and integrate dispatches")
    data = data[:start] + fog + data[end:]
    return data.replace(b'</CommandQueue>', b'<Stage id="PhotoCleanCapture" enabled="false"></Stage>\n  </CommandQueue>')


def mark_standard_combine(source, dest, tools, fragment):
    # Both original modules have been hash-checked. Their per-frame uniforms
    # use different SPIR-V IDs, but the framebuffer dimensions are member 32.
    pointer, uniforms, zero = (572, 570, 542) if fragment else (583, 580, 581)
    result, red, green, blue = (1202, 2190, 2219, 2248) if fragment else (1212, 2230, 2259, 2288)
    marker = 0.75 if fragment else 0.875
    output = f"%{result} = OpCompositeConstruct %440 %{red} %{green} %{blue}"
    dest.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=dest.parent) as tmp:
        asm = Path(tmp) / "standard.spvasm"
        subprocess.run([tools / "spirv-dis.exe", "--raw-id", source, "-o", asm], check=True)
        text = asm.read_text(encoding="utf-8")
        text = replace_once(text, "%33 = OpFunction", f"""
%sizeMember = OpConstant %53 32
%testWidth = OpConstant %35 1920
%testHeight = OpConstant %35 1080
%stockMarker = OpConstant %35 {marker}
%33 = OpFunction""")
        text = replace_once(text, output + " %144", f"""
%widthPtr = OpAccessChain %{pointer} %{uniforms} %{zero} %{zero} %sizeMember %141
%heightPtr = OpAccessChain %{pointer} %{uniforms} %{zero} %{zero} %sizeMember %145
%width = OpLoad %35 %widthPtr
%height = OpLoad %35 %heightPtr
%widthOK = OpFOrdEqual %155 %width %testWidth
%heightOK = OpFOrdEqual %155 %height %testHeight
%matchSize = OpLogicalAnd %155 %widthOK %heightOK
%alpha = OpSelect %35 %matchSize %stockMarker %144
{output} %alpha""")
        asm.write_text(text, encoding="utf-8")
        binary = Path(tmp) / "standard.spv"
        subprocess.run([tools / "spirv-as.exe", "--target-env", "vulkan1.1",
                        "--preserve-numeric-ids", asm, "-o", binary], check=True)
        subprocess.run([tools / "spirv-val.exe", "--target-env", "vulkan1.1", binary], check=True)
        binary.replace(dest)
    print(dest.name, sha256(dest.read_bytes()).hexdigest())


def build(source, output, tools):
    for file, digest in STOCK.items():
        data = (source / file).read_bytes()
        if sha256(data).hexdigest() != digest:
            raise ValueError(f"Unexpected stock asset: {file}")
        if file == PIPELINE:
            data = camera_pipeline(data)
        elif file == UI:
            block, = re.findall(rb'context \[ [^\r\n]+ \] SCREENEFFECT_VR\s*\{[^}]+\}', data)
            data = data.replace(block, block + b'\n\n' + block.replace(b'] SCREENEFFECT_VR', b'] NMSPHOTO_VR'))
        else:
            # Only the added context references these copies. Substitute float 1.0
            # for the final vignette operand of OpVectorTimesScalar; keep its RGB input.
            if 'VERT' not in file.name:
                mark_standard_combine(source / file, output / file, tools, 'FRAG' in file.name)
                result, colour, factor = (1186, 1159, 1183) if 'FRAG' in file.name else (1196, 1169, 1193)
                instruction = struct.pack('<5I', 5 << 16 | 142, 47, result, colour, factor)
                one = struct.pack('<4I', 4 << 16 | 43, 35, 144, 0x3f800000)
                if data.count(instruction) != 1 or data.count(one) != 1:
                    raise ValueError("Unexpected vignette instruction")
                data = data.replace(instruction, instruction[:-4] + struct.pack('<I', 144))
                # Tag the alpha channel of the final RGBA value. Steam's JPEG
                # uses RGB. The standard context has its own pair of signatures.
                if 'FRAG' in file.name:
                    rgba = (1202, 2190, 2219, 2248)
                    alpha, bits = 823, 0x3e800000  # 0.25
                else:
                    rgba = (1212, 2230, 2259, 2288)
                    alpha, bits = 230, 0x3f000000  # 0.5
                construct = struct.pack('<7I', 7 << 16 | 80, 440, *rgba, 144)
                constant = struct.pack('<4I', 4 << 16 | 43, 35, alpha, bits)
                if data.count(construct) != 1 or data.count(constant) != 1:
                    raise ValueError("Unexpected final RGBA or diagnostic alpha constant")
                data = data.replace(construct, construct[:-4] + struct.pack('<I', alpha))
            file = file.with_name(file.name.replace('SCREENEFFECT_VR', 'NMSPHOTO_VR'))
        dest = output / file
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_bytes(data)
        print(file, sha256(data).hexdigest())


if __name__ == "__main__":
    build(*(Path(arg) for arg in sys.argv[1:4]))
