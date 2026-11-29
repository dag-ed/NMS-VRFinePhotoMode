"""Build an offline diagnostic variant of the verified photo fragment shader."""
import argparse
from hashlib import sha256
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory

from build_combine_comparison import replace_once


BUILD = Path(__file__).resolve().parents[1] / "build"
FRAGMENT = Path("SHADERS/CODE/BIN/PC/UI_FRAG_NMSPHOTO_VR_0.SPV")
PHOTO_HASH = "cb375c9b7018d1daf2b32ebca597e33f29520fbb52c7b72253bc43d46e5b5c31"


def build(tools):
    source = BUILD / "stock-effects-mod-186686" / FRAGMENT
    if sha256(source.read_bytes()).hexdigest() != PHOTO_HASH:
        raise ValueError("Photo fragment shader has changed")
    dest = BUILD / "space-path" / "diagnostic" / FRAGMENT
    dest.parent.mkdir(exist_ok=True, parents=True)
    with TemporaryDirectory(dir=dest.parent) as directory:
        asm = Path(directory) / "photo.spvasm"
        binary = asm.with_suffix(".spv")
        subprocess.run([tools / "spirv-dis.exe", "--raw-id", source, "-o", asm], check=True)
        code = asm.read_text(encoding="utf-8")
        code = replace_once(code, "%33 = OpFunction", """%base = OpConstant %35 0.03125
%span = OpConstant %35 0.0625
%routeScale = OpConstant %35 0.125
%33 = OpFunction""")
        # Block 839 resamples the scene after the fullscreen normal/refraction test.
        code = replace_once(code, "%840 = OpLabel",
                            "%840 = OpLabel\n%localRead = OpPhi %35 %154 %827 %461 %839")
        code = replace_once(code, "%728 = OpLabel",
                            "%728 = OpLabel\n%firstRead = OpPhi %35 %154 %34 %localRead %840")
        # Condition 1021 reaches the second scene resample at instruction 1094.
        # Start the four bands at 1/32 + {0, 1/4, 1/2, 3/4}. This stays within
        # [0,1] and excludes all four alpha values used by the old route markers.
        # Within each band store Y/(1+Y) from the first, unmodified scene sample.
        output = "%1202 = OpCompositeConstruct %440 %2190 %2219 %2248"
        code = replace_once(code, output + " %823", f"""
%four = OpFAdd %35 %461 %461
%secondRead = OpSelect %35 %1021 %four %154
%route = OpFAdd %35 %firstRead %secondRead
%routeOffset = OpFMul %35 %routeScale %route
%band = OpFAdd %35 %base %routeOffset
%luma = OpDot %35 %585 %941
%positive = OpExtInst %35 %30 FMax %154 %luma
%denom = OpFAdd %35 %144 %positive
%level = OpFDiv %35 %positive %denom
%scaled = OpFMul %35 %span %level
%probeAlpha = OpFAdd %35 %band %scaled
{output} %probeAlpha""")
        asm.write_text(code, encoding="utf-8")
        subprocess.run([tools / "spirv-as.exe", "--target-env", "vulkan1.1",
                        "--preserve-numeric-ids", asm, "-o", binary], check=True)
        subprocess.run([tools / "spirv-val.exe", "--target-env", "vulkan1.1", binary], check=True)
        binary.replace(dest)
    return dest


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tools", type=Path, help="Directory containing the SPIR-V Tools executables")
    print(build(parser.parse_args().tools))
