"""Exercise private resource acquisition and release while rendering on the stock path."""
import private_camera_trial


class PipelineAllocationTrial(private_camera_trial.PrivateCameraTrial):
    __description__ = "Private pipeline allocation with standard VR photo rendering"
    render_private = False
