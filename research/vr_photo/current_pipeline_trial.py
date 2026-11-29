"""Isolate the photo camera using the pipeline already bound to this shutter."""
import mono_camera_trial


class CurrentPipelineCameraTrial(mono_camera_trial.MonoCameraTrial):
    __description__ = "Independent mono photo camera using the active screenshot pipeline"
    camera_description = "independent mono, active screenshot pipeline"

    def photo_pipeline(self, manager, current):
        # render() verifies this handle against the current photo request.
        return current
