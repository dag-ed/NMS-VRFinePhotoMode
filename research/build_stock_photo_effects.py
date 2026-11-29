"""Build the shutter-selectable stock renderer assets for Steam build 26918301."""
from hashlib import sha256
from pathlib import Path
import re
import struct
import sys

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


def instruction(opcode, *operands):
    return struct.pack(f"<{len(operands) + 1}I", ((len(operands) + 1) << 16) | opcode, *operands)


def mark_standard_combine(data, fragment):
    # The input modules are checked against STOCK first. These are the IDs
    # preserved by the original spirv-as build, including its generator word.
    pointer, uniforms, zero = (572, 570, 542) if fragment else (583, 580, 581)
    result, red, green, blue = (1202, 2190, 2219, 2248) if fragment else (1212, 2230, 2259, 2288)
    marker = 0x3f400000 if fragment else 0x3f600000
    op_constant, op_function, op_access_chain = 43, 54, 65
    op_load, op_equal, op_and, op_select, op_construct = 61, 180, 167, 169, 80
    first_function = instruction(op_function, 31, 33, 0, 32)
    constants = b"".join((
        instruction(op_constant, 53, 37, 32),
        instruction(op_constant, 35, 38, 0x44f00000),  # 1920.0
        instruction(op_constant, 35, 39, 0x44870000),  # 1080.0
        instruction(op_constant, 35, 40, marker),
    ))
    alpha = b"".join((
        instruction(op_access_chain, pointer, 41, uniforms, zero, zero, 37, 141),
        instruction(op_access_chain, pointer, 42, uniforms, zero, zero, 37, 145),
        instruction(op_load, 35, 43, 41),
        instruction(op_load, 35, 44, 42),
        instruction(op_equal, 155, 45, 43, 38),
        instruction(op_equal, 155, 46, 44, 39),
        instruction(op_and, 155, 48, 45, 46),
        instruction(op_select, 35, 49, 48, 40, 144),
    ))
    old_output = instruction(op_construct, 440, result, red, green, blue, 144)
    new_output = instruction(op_construct, 440, result, red, green, blue, 49)
    data = replace_once(data, first_function, constants + first_function)
    data = replace_once(data, old_output, alpha + new_output)
    return data[:8] + struct.pack("<I", 0x00070000) + data[12:]


def build(source, output):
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
                standard = mark_standard_combine(data, 'FRAG' in file.name)
                target = output / file
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_bytes(standard)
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
    build(*(Path(arg) for arg in sys.argv[1:3]))
