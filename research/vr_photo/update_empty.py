"""Test the update callback boundary without reading the game state."""
from nmspy.data.types import cGcApplication
from pymhf import Mod


class PhotoEmptyUpdate(Mod):
    __description__ = "VR save-load comparison with an empty update callback"

    @cGcApplication.Update.before
    def update(self, app):
        pass
