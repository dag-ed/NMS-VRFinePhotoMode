"""Persist the diagnostic screenshot buffer while it still belongs to the shutter."""
import ctypes as C
from datetime import datetime
import logging
from pathlib import Path
from uuid import uuid4

from current_pipeline_trial import CurrentPipelineCameraTrial


CAPTURES = Path(__file__).resolve().parents[2] / "build/combine-comparison/captures"


class CombineProbe(CurrentPipelineCameraTrial):
    __description__ = "Same-shot VR final combine brightness comparison"
    capture_directory = CAPTURES

    def observe_pixels(self, data, width, height, fmt):
        if (width, height, fmt) != (1920, 1080, 10):
            logging.warning("Comparison requires the 1920x1080 RGBA16F photo target")
            return
        stamp = datetime.now().strftime("%Y%m%d-%H%M%S")
        self.capture_directory.mkdir(parents=True, exist_ok=True)
        raw = self.capture_directory / f"{stamp}-{uuid4().hex[:8]}.rgba16f"
        temporary = raw.with_suffix(".partial")
        pixels = (C.c_ubyte * (width * height * 8))()
        if not self.read_field(data, pixels):
            logging.warning("Screenshot buffer could not be copied")
            return
        try:
            with temporary.open("xb") as stream:
                stream.write(memoryview(pixels).cast("B"))
            temporary.replace(raw)
            logging.info("Comparison frame saved: %s", raw.name)
        finally:
            temporary.unlink(missing_ok=True)
