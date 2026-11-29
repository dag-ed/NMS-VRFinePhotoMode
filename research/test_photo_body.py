"""Photo-only model selection and restoration with a paused local player."""
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent / "vr_photo"))
import photo_body as body


class PhotoBodyTest(unittest.TestCase):
    def setUp(self):
        self.scene = 100
        self.player = self.scene + body.PLAYER
        self.model = 1000
        self.fields = {self.player + body.MODEL: self.model, self.model: self.player}
        self.active = True
        self.stock = 2
        self.applied = []
        self.controller = body.PhotoBody(0, self.read, lambda: self.active)
        self.controller.refresh = self.refresh
        self.hook = self.enterContext(patch.object(body, "MinHook")).return_value
        self.hook.original.side_effect = lambda model: self.stock

    def read(self, address, out):
        if address not in self.fields:
            return False
        out.value = self.fields[address]
        return True

    def refresh(self, model):
        mode = self.controller.select(model) if self.controller.enabled else self.stock
        self.fields[model + body.MODEL_MODE] = mode
        self.applied.append(mode)

    def test_repeated_entry_exit_refresh_and_selection(self):
        for _ in range(2):
            self.controller.change(self.scene, True)
            self.controller.change(self.scene, True)
            self.assertEqual(self.controller.select(self.model + 1), 2)
            self.active = False
            self.assertEqual(self.controller.select(self.model), 2)
            self.controller.change(self.scene, False)
            self.active = True
        self.assertEqual(self.applied, [4, 2, 4, 2])
        self.assertEqual(self.hook.disable.call_count, 2)

    def test_other_native_modes_and_changed_player(self):
        self.controller.change(self.scene, True)
        for self.stock in (0, 1, 4):
            self.assertEqual(self.controller.select(self.model), self.stock)
        self.fields[self.model] = self.player + 1
        self.controller.change(self.scene, False)
        self.assertFalse(self.controller.enabled)
        self.assertEqual(self.applied, [4])
        self.controller.change(self.scene, True)
        self.assertFalse(self.controller.enabled)


if __name__ == "__main__":
    unittest.main()
