"""The shutter uses the player's HUD choice even when capture hides the UI."""
from pathlib import Path
from threading import Lock
from types import SimpleNamespace
import sys
import unittest
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parent / "vr_photo"))
from photo_frame import PhotoFrame
from stock_effects_186686 import StockEffects186686


class ControlsTest(unittest.TestCase):
    @patch("stock_effects_186686.photo_address.stamp")
    @patch("stock_effects_186686.photo_address.current_address", return_value=("123456789ABC", "Euclid"))
    def test_readback_after_exit_and_new_shot(self, location, stamp):
        mod = object.__new__(StockEffects186686)
        mod.settings = SimpleNamespace(include_glyphs=True, width=2560, height=1440)
        mod.shortcut = True
        mod.photo_ui = 100
        mod.scene = SimpleNamespace(value=900)
        mod.local_photo = Mock(return_value=True)
        mod.resolve_texture = lambda target, level: target + 100
        mod.trace_lock = Lock()
        mod.photo_addresses = {}
        mod.finder = mod.photo_body = mod.dispatch_trace = None
        mod.retry_restore = False
        mod.read_photo_pixel = Mock(return_value=(1, 1, 1, 1))
        ui = 1000
        fields = {ui + 0x9BC: 1, ui + 0x9BD: 0, ui + 0x70: 1, 102: 10, 103: 10}

        def read(address, field):
            field.value = fields[address]
            return True

        mod.read_field = read
        mod.shutter_started(ui)
        mod.local_photo.return_value = False
        mod.photo_pause_changed(False)
        mod.local_photo.return_value = True
        fields[ui + 0x70] = 2
        fields[ui + 0x9BD] = 1
        mod.shutter_started(ui)
        mod.observe_photo_pixels(102, 234, 2560, 1440)
        stamp.assert_not_called()
        mod.observe_photo_pixels(101, 123, 2560, 1440)
        mod.observe_photo_pixels(101, 123, 2560, 1440)
        stamp.assert_called_once_with(123, 2560, 1440, location.return_value)
        fields[ui + 0x9BD] = 0
        mod.settings.include_glyphs = False
        mod.shutter_started(ui)
        self.assertFalse(mod.photo_addresses)

    def test_local_capture_without_permission_to_pause(self):
        mod = object.__new__(StockEffects186686)
        mod.scene = SimpleNamespace(value=900)
        mod.mode = SimpleNamespace(value=5)
        mod.allow = SimpleNamespace(value=0)
        mod.photo_ui = 100
        def read_photo_state(address, state):
            self.assertEqual(address, 1000 + 0x9A4)
            state.value = 2
            return True
        mod.read_field = read_photo_state
        self.assertTrue(mod.local_photo(900))
        self.assertFalse(mod.local_photo(900, (1,)))
        self.assertFalse(mod.local_photo(899))
        mod.mode.value = 0
        self.assertFalse(mod.local_photo(900))

    def test_body_remains_active_in_editor_then_restores_on_exit(self):
        mod = object.__new__(StockEffects186686)
        mod.shortcut = True
        mod.scene = SimpleNamespace(value=900)
        mod.photo_ui = 100
        mod.photo_body = Mock(enabled=True)
        mod.eye_ready = True
        mod.local_photo = Mock(side_effect=[True, False])
        mod.finder = None
        mod.retry_restore = False
        mod.photo_pause_changed(False)
        mod.photo_body.change.assert_called_with(900, True)
        mod.photo_pause_changed(False)
        mod.photo_body.change.assert_called_with(900, False)

    def test_frame_respects_both_settings_without_recreating_each_frame(self):
        frame = object.__new__(PhotoFrame)
        frame.origin = (0, 0, 0)
        frame.api = Mock()
        frame.api.show_frame.return_value = frame.api.hide_frame.return_value = 0
        frame.visible = False
        options = SimpleNamespace(show_frame=True, fov=60, width=2560, height=1440)
        for visible in (True, True, False, False, True):
            frame.set_visible(options, visible)
        options.show_frame = False
        frame.set_visible(options, True)
        self.assertEqual(frame.api.show_frame.call_count, 2)
        self.assertEqual(frame.api.hide_frame.call_count, 2)


if __name__ == "__main__":
    unittest.main()
