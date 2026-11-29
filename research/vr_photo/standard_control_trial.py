"""Compare repeated photo-mode entry without requesting the private resource."""
import logging

import no_vignette_trial


class StandardControlTrial(no_vignette_trial.NoVignetteTrial):
    __description__ = "Standard VR photo rendering without private resource acquisition"

    def photo_pause_changed(self, active):
        logging.getLogger("NMS.VRPhoto").info("Standard control: %s, private resource unused",
                                              "entered" if active else "exited")

    def photo_pipeline(self, manager, current):
        logging.getLogger("NMS.VRPhoto").info("Standard control: rendering with standard VR %d", current)
        return current
