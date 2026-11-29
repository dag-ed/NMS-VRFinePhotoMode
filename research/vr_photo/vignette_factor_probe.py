"""Capture the tagged scalar actually applied to the screenshot colour."""
from pathlib import Path

from combine_probe import CombineProbe


class VignetteFactorProbe(CombineProbe):
    __description__ = "Same-shot VR vignette factor and output brightness"
    capture_directory = Path(__file__).resolve().parents[2] / "build/vignette-factor/captures"
