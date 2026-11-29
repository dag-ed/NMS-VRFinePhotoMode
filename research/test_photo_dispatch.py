"""Photo command matching regressions. Run with the project's photo SDK Python."""
from pathlib import Path
import sys
import unittest
from types import SimpleNamespace
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parent / "vr_photo"))
from stock_effects_186686 import (
    ENABLED, INTEGER_VALUE, PHOTO_VARIABLES, STAGES, VARIABLES, PhotoDispatch, StockEffects186686,
)


class PhotoDispatchTests(unittest.TestCase):
    def setUp(self):
        self.shot = PhotoDispatch(camera_field=8, scene=1, target=2, pipeline=3, index=4)

    def test_late_submission_does_not_match_a_reused_ticket(self):
        self.assertFalse(self.shot.claim_dispatch(12, restore_pending=False))
        self.shot.record_submission(12)
        self.assertFalse(self.shot.claim_dispatch(12, restore_pending=False))

    def test_full_ticket_can_be_claimed_only_once_and_after_restoration(self):
        ticket = (2 << 32) + 12
        self.shot.record_submission(ticket)
        self.assertFalse(self.shot.claim_dispatch(12, restore_pending=False))
        self.assertFalse(self.shot.claim_dispatch(ticket, restore_pending=True))
        self.assertTrue(self.shot.claim_dispatch(ticket, restore_pending=False))
        self.assertFalse(self.shot.claim_dispatch(ticket, restore_pending=False))

    def test_ambiguous_submission_skips_both_commands(self):
        self.shot.record_submission(12)
        self.shot.record_submission(13)
        self.assertFalse(self.shot.claim_dispatch(12, restore_pending=False))
        self.assertFalse(self.shot.claim_dispatch(13, restore_pending=False))


class BaseThumbnailTests(unittest.TestCase):
    def test_native_base_camera_modes_and_restore(self):
        mod = object.__new__(StockEffects186686)
        scene, context, camera = 1000, 2000, 1 << 19
        owner = scene + 0x87F9E0 + 0x209B0
        mod.mode = SimpleNamespace(value=5)
        mod.base_scene = SimpleNamespace(value=20)
        mod.scene_ready = Mock(return_value=True)
        mod.resolve_texture = Mock(return_value=3000)
        mod.find_stage = lambda _, pipe, name: {b"UI": 3, b"PhotoCleanCapture": 5}[name]
        mod.count_stages = Mock(return_value=7)
        mod.set_stage, mod.copy_scene_state, mod.configure_lens = Mock(), Mock(), Mock()
        mod.calls = SimpleNamespace(stack=[None])
        fields = {owner: (12, 18), 3016: (640, 360), context + 8: camera,
                  context + 0x3C: (0.1, 5000), 0x504D300: 95, 0x504D2B0: 70}

        def read(addr, field):
            value = fields[addr]
            if isinstance(value, tuple):
                field[:] = value
            else:
                field.value = value
            return True

        mod.read_field = read
        with patch("stock_effects_186686._internal.BASE_ADDRESS", 0):
            for mode, third_person, fov in ((4, 1, 35), (4, 0, 37.5), (5, 0, 47.5),
                                            (6, 1, 37.5), (15, 1, 37.5)):
                with self.subTest(mode=mode, third_person=third_person):
                    fields[scene + 0x28335] = third_person
                    mod.camera_in_mode = lambda _, n: n == mode
                    args = (context, 18, 12, owner + 16, 37.5, 1.8, 1, 0, 1, 0)
                    mod.calls.stack = [None]
                    self.assertEqual(mod.base_thumbnail_draw(scene, *args),
                                     (context, 20, 12, owner + 16, fov, 16 / 9, 1, 0, 0, 0))
                    mod.end_draw(*args)
                    lens = mod.configure_lens.call_args.args
                    self.assertEqual(lens[:3], (camera, 37.5, 1.8))
                    self.assertEqual(lens[-2:], (0, 1))
        fields[3016] = (2560, 1440)
        self.assertIsNone(mod.base_thumbnail_draw(scene, *args))


class PhotoVariablesTests(unittest.TestCase):
    def test_shutter_copies_selected_effects_at_each_shot(self):
        mod = object.__new__(StockEffects186686)
        source, photo = 15, 20
        stage_counts = {source: 2, photo: 3}
        mod.count_stages = lambda handle, kind: stage_counts[handle] if kind == STAGES else 0
        variables = PHOTO_VARIABLES + (b"Upscaling",)
        mod.find_variable = lambda _, handle, name: handle + variables.index(name)
        properties = {}
        initial = (1, 3, 1, 0, 1, 1, 1, 3, 2, 5)
        changed = (1, 0, 1, 0, 0, 0, 0, 1, 0, 5)

        def set_source(values):
            for name, value in zip(variables, values, strict=True):
                index = mod.find_variable(None, source, name)
                properties[source, VARIABLES, index, INTEGER_VALUE] = value

        def read_values(handle):
            return tuple(mod.get_stage(handle, VARIABLES, mod.find_variable(None, handle, name),
                                       INTEGER_VALUE) for name in variables)

        set_source(initial)
        properties[source, STAGES, 0, ENABLED] = 1
        mod.get_stage = lambda *key: properties.get(key, 0)
        mod.set_stage = lambda handle, kind, index, field, value: properties.__setitem__(
            (handle, kind, index, field), value)

        mod.copy_scene_state(source, photo)
        self.assertEqual(read_values(photo), (0,) * len(variables))
        self.assertEqual(mod.get_stage(photo, STAGES, 0, ENABLED), 1)
        mod.copy_scene_state(source, photo, include_photo_variables=True)
        self.assertEqual(read_values(photo), initial[:-1] + (0,))
        set_source(changed)
        mod.copy_scene_state(source, photo, include_photo_variables=True)
        self.assertEqual(read_values(photo), changed[:-1] + (0,))


if __name__ == "__main__":
    unittest.main()
