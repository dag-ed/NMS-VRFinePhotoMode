"""Use the retained private pipeline only for the independent photo shutter."""
import retained_pipeline_trial


class RetainedCameraTrial(retained_pipeline_trial.RetainedPipelineTrial):
    __description__ = "Render shutter photos using the retained mask-free VR pipeline"
    render_private = True
