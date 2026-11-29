"""Verify desktop, custom and legacy photo settings without starting NMS."""
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from vr_photo.photo_core import Settings


class PhotoResolutionTests(unittest.TestCase):
    def setUp(self):
        directory = TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        root = Path(directory.name)
        self.game = root / "Binaries/NMS.exe"
        self.graphics = self.game.parent / "SETTINGS/TKGRAPHICSSETTINGS.MXML"
        self.graphics.parent.mkdir(parents=True)
        self.settings = root / "photo_settings.json"
        defaults = Path(__file__).with_name("vr_photo") / self.settings.name
        self.settings.write_bytes(defaults.read_bytes())
        self.write_graphics(self.graphics, 3440, 1440)
        self.write_graphics(self.graphics.with_name("TKGRAPHICSSETTINGS.VR.MXML"), 1920, 1080)

    @staticmethod
    def write_graphics(path, width, height):
        path.write_text(f'<Data template="TkGraphicsSettings">'
                        f'<Property name="ResolutionWidth" value="{width}" />'
                        f'<Property name="ResolutionHeight" value="{height}" />'
                        '</Data>', encoding="utf-8")

    def test_default_uses_desktop_and_leaves_vertical_fov_configurable(self):
        settings = Settings(self.settings, self.game)
        self.assertEqual((settings.width, settings.height), (3440, 1440))
        self.assertEqual(settings.resolution_source, "desktop")
        self.assertEqual(settings.fov, 60)

        data = json.loads(self.settings.read_text(encoding="utf-8"))
        data.update(vertical_fov=43.5)
        self.settings.write_text(json.dumps(data), encoding="utf-8")
        settings = Settings(self.settings, self.game)
        self.assertEqual((settings.width, settings.height, settings.fov), (3440, 1440, 43.5))

    def test_custom_and_unversioned_settings_keep_explicit_dimensions(self):
        data = json.loads(self.settings.read_text(encoding="utf-8"))
        data.update(width=1537, height=997, resolution_mode="custom")
        for mode in ("custom", None):
            with self.subTest(mode=mode):
                if mode is None:
                    data.pop("resolution_mode")
                self.settings.write_text(json.dumps(data), encoding="utf-8")
                settings = Settings(self.settings, self.game)
                self.assertEqual((settings.width, settings.height), (1537, 997))

    def test_unavailable_desktop_uses_custom_fallback(self):
        for content in (None, "<Data", "<Data />",
                        '<Data><Property name="ResolutionWidth" value="8192" />'
                        '<Property name="ResolutionHeight" value="4320" /></Data>'):
            with self.subTest(content=content), self.assertLogs("NMS.VRPhoto", level="WARNING"):
                if content is None:
                    self.graphics.unlink()
                else:
                    self.graphics.write_text(content, encoding="utf-8")
                settings = Settings(self.settings, self.game)
                self.assertEqual((settings.width, settings.height), (2560, 1440))
                self.assertEqual(settings.resolution_source, "custom fallback")
