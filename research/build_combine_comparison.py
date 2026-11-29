"""Instrument the verified NMS 7.14 VR Combine shader's alpha for one local capture."""
import argparse
import hashlib
from pathlib import Path
import subprocess
import tempfile


ASSET = Path("SHADERS/CODE/BIN/PC/UI_FRAG_SCREENEFFECT_VR_0.SPV")
STOCK = "ba92e1fe56e04c4e126e1f635801bfd62a5af04e9b8de667a4337323400d059c"


def replace_once(text, old, new):
    if text.count(old) != 1:
        raise ValueError(f"Unexpected 7.14 shader layout: {old}")
    return text.replace(old, new)


def build(source, tools, output, factor=False, neutralize=False, private_camera=False):
    if hashlib.sha256(source.read_bytes()).hexdigest() != STOCK:
        raise ValueError("Unexpected stock VR fragment shader")
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent) as tmp:
        asm = Path(tmp) / "shader.spvasm"
        subprocess.run([tools / "spirv-dis.exe", "--raw-id", source, "-o", asm], check=True)
        text = asm.read_text(encoding="utf-8")
        assert 'OpName %581 "gBufferMap"' in text
        assert '%584 = OpImageSampleExplicitLod %440 %582 %545 Lod %154' in text
        assert '%585 = OpVectorShuffle %47 %584 %584 0 1 2' in text
        assert 'OpMemberName %562 32 "gFrameBufferSizeVec4"' in text
        text = replace_once(text, '"main" %541 %1204', '"main" %541 %1204 %coord')
        text = replace_once(text, 'OpDecorate %541 Location 0',
                            'OpDecorate %coord BuiltIn FragCoord\nOpDecorate %541 Location 0')
        text = replace_once(text, '%33 = OpFunction', """
%coordType = OpTypePointer Input %440
%coord = OpVariable %coordType Input
%member = OpConstant %53 32
%w = OpConstant %35 1920
%h = OpConstant %35 1080
%red = OpConstant %35 0.2126
%green = OpConstant %35 0.7152
%blue = OpConstant %35 0.0722
%weights = OpConstantComposite %47 %red %green %blue
%low = OpConstant %35 0.125
%high = OpConstant %35 0.625
%span = OpConstant %35 0.25
%stripe = OpConstant %140 32
%one = OpConstant %140 1
%33 = OpFunction""")
        # Write neither the original colour channels nor any descriptors. Only the
        # photo-size draw carries telemetry. Alternating bands identify its alpha.
        text = replace_once(text, "OpStore %1204 %1202", """
%pw = OpAccessChain %572 %570 %542 %542 %member %542
%ph = OpAccessChain %572 %570 %542 %542 %member %145
%fw = OpLoad %35 %pw
%fh = OpLoad %35 %ph
%widthOK = OpFOrdEqual %155 %fw %w
%heightOK = OpFOrdEqual %155 %fh %h
%isPhoto = OpLogicalAnd %155 %widthOK %heightOK
%frag = OpLoad %440 %coord
%x = OpCompositeExtract %35 %frag 0
%ix = OpConvertFToU %140 %x
%block = OpUDiv %140 %ix %stripe
%bit = OpBitwiseAnd %140 %block %one
%odd = OpIEqual %155 %bit %one
%band = OpSelect %35 %odd %high %low
%dot = OpDot %35 %585 %weights
%lum = OpExtInst %35 %30 FMax %dot %154
%denom = OpFAdd %35 %144 %lum
%mapped = OpFDiv %35 %lum %denom
%level = OpFMul %35 %mapped %span
%encoded = OpFAdd %35 %band %level
%alpha = OpSelect %35 %isPhoto %encoded %144
%colour = OpCompositeInsert %440 %alpha %1202 3
OpStore %1204 %colour""")
        if factor or neutralize:
            # This is the scalar actually multiplied into RGB before tone mapping.
            if "%1186 = OpVectorTimesScalar %47 %1159 %1183" not in text:
                raise ValueError("Stock vignette multiplier not found")
            start = text.index("%dot = OpDot")
            end = text.index("%encoded = OpFAdd", start)
            text = text[:start] + "%level = OpFMul %35 %1183 %span\n" + text[end:]
            # Distinguish this probe's data from the older brightness encoding.
            text = replace_once(text, "%odd %high %low", "%odd %low %high")
        if neutralize:
            # The first two per-frame clip distances carry the private camera's
            # tag. A matching render size alone must never change RGB.
            text = replace_once(text, "%33 = OpFunction", """
%clipMember = OpConstant %53 30
%tagMask = OpConstant %140 255
%tagNear = OpConstant %140 91
%tagFar = OpConstant %140 167
%33 = OpFunction""")
            s = text.index("%pw = OpAccessChain")
            e = text.index("%frag = OpLoad", s)
            size_check = text[s:e]
            text = text[:s] + text[e:]
            text = replace_once(text, "%1186 = OpVectorTimesScalar %47 %1159 %1183", size_check + """
%clipX = OpAccessChain %572 %570 %542 %542 %clipMember %542
%clipY = OpAccessChain %572 %570 %542 %542 %clipMember %145
%cx = OpLoad %35 %clipX
%cy = OpLoad %35 %clipY
%xBits = OpBitcast %140 %cx
%yBits = OpBitcast %140 %cy
%xTag = OpBitwiseAnd %140 %xBits %tagMask
%yTag = OpBitwiseAnd %140 %yBits %tagMask
%nearOK = OpIEqual %155 %xTag %tagNear
%farOK = OpIEqual %155 %yTag %tagFar
%clipOK = OpLogicalAnd %155 %nearOK %farOK
%correct = OpLogicalAnd %155 %isPhoto %clipOK
%effective = OpSelect %35 %correct %144 %1183
%1186 = OpVectorTimesScalar %47 %1159 %effective""")
            text = replace_once(text, "%level = OpFMul %35 %1183 %span",
                                "%level = OpFMul %35 %effective %span")
            if private_camera:
                text = replace_once(text, "%alpha = OpSelect %35 %isPhoto",
                                    "%alpha = OpSelect %35 %correct")
        asm.write_text(text, encoding="utf-8")
        binary = Path(tmp) / "verified.spv"
        subprocess.run([tools / "spirv-as.exe", "--target-env", "vulkan1.1", "--preserve-numeric-ids",
                        asm, "-o", binary], check=True)
        subprocess.run([tools / "spirv-val.exe", "--target-env", "vulkan1.1", binary], check=True)
        binary.replace(output)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("tools", type=Path)
    parser.add_argument("mod_directory", type=Path)
    parser.add_argument("--factor", action="store_true")
    parser.add_argument("--neutralize", action="store_true")
    parser.add_argument("--private-camera", action="store_true")
    args = parser.parse_args()
    build(args.source, args.tools, args.mod_directory / ASSET, args.factor,
          args.neutralize or args.private_camera, args.private_camera)
