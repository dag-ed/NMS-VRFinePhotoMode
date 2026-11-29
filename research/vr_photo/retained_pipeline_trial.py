"""Hold one private pipeline reference across photo-mode entries in this one-run comparison."""
import logging

import pipeline_allocation_trial


class RetainedPipelineTrial(pipeline_allocation_trial.PipelineAllocationTrial):
    __description__ = "Retain one private pipeline, with all photos rendered on standard VR"
    attempted = False

    def photo_pause_changed(self, active):
        if active and not self.attempted:
            self.attempted = True
            super().photo_pause_changed(True)
        logging.getLogger("NMS.VRPhoto").info("Retention comparison: %s, held handle %d",
                                              "entered" if active else "exited", self.private.value)
