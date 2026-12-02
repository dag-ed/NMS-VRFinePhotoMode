import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import Mock, patch

from virtual_photo_agent import Agent, DEFAULT_MAX_FRAME_AGE, find_terms, verify_session


class VirtualPhotoAgentTests(unittest.TestCase):
    def setUp(self):
        self.mirror = Mock()
        self.mirror.request.return_value = {"dashboard": False, "active": True}
        self.ocr = Mock(return_value={"ocr_ms": 23, "lines": [{"text": "オプション", "box": [12, 15, 88, 22]}]})
        self.input = Mock()
        self.now = Mock(return_value=10.0)
        self.agent = Agent(self.mirror, self.ocr, self.input, self.now)

    def test_japanese_terms_match_without_ocr_inserted_spaces(self):
        lines = [{"text": "フ ォ ト モ ー ド", "box": [1, 2, 3, 4]}]
        self.assertEqual(find_terms(lines, ["フォトモード", "カメラ"]), {"フォトモード": lines[0]})

    def test_one_action_requires_one_current_observation(self):
        observed = self.agent.handle({"op": "observe", "terms": ["オプション"]})
        self.assertEqual(observed["matches"]["オプション"]["box"], [12, 15, 88, 22])
        command = {"op": "act", "frame": observed["frame"], "side": "right", "aim": [12, 4], "press": "trigger"}
        self.agent.handle(command)
        self.input.assert_called_once_with(["right", "--aim", "12", "4", "--press", "trigger"])
        with self.assertRaisesRegex(ValueError, "fresh observation"):
            self.agent.handle(command)

    def test_aged_observation_and_changed_focus_do_not_send_input(self):
        observed = self.agent.handle({"op": "observe"})
        self.now.return_value += DEFAULT_MAX_FRAME_AGE + 1
        command = {"op": "act", "frame": observed["frame"], "side": "right", "press": "trigger"}
        with self.assertRaisesRegex(ValueError, "fresh observation"):
            self.agent.handle(command)
        observed = self.agent.handle({"op": "observe"})
        self.mirror.request.return_value["dashboard"] = True
        with self.assertRaisesRegex(ValueError, "dashboard"):
            self.agent.handle(dict(command, frame=observed["frame"]))
        self.input.assert_not_called()

    def test_no_focused_game_returns_no_actionable_frame(self):
        self.mirror.request.return_value["active"] = False
        self.assertIsNone(self.agent.handle({"op": "observe"})["frame"])
        self.ocr.assert_not_called()

    def test_known_ocr_screen_does_not_call_decisions(self):
        decide = Mock()
        self.agent.decide = decide
        self.ocr.return_value["lines"][0]["text"] = "最新情報とアップデート情報"
        self.assertEqual(self.agent.handle({"op": "observe"})["screen"],
                         {"state": "title", "source": "ocr"})
        decide.assert_not_called()

    def test_dashboard_is_reported_without_a_screenshot_or_decisions(self):
        decide = Mock()
        self.agent.decide = decide
        self.mirror.request.return_value["dashboard"] = True
        observed = self.agent.handle({"op": "observe"})
        self.assertIsNone(observed["frame"])
        self.assertEqual(observed["screen"], {"state": "steamvr_dashboard", "source": "steamvr"})
        self.ocr.assert_not_called()
        decide.assert_not_called()

    def test_dashboard_visible_in_the_mirror_blocks_input(self):
        previous = self.agent.handle({"op": "observe"})
        decide = Mock()
        self.agent.decide = decide
        for label in ("ゲ ー ム を 再 開", "Resume Game"):
            with self.subTest(label=label):
                self.ocr.return_value["lines"][0]["text"] = label
                observed = self.agent.handle({"op": "observe"})
                self.assertIsNone(observed["frame"])
                self.assertTrue(observed["dashboard"])
                self.assertEqual(observed["screen"], {"state": "steamvr_dashboard", "source": "ocr"})
                with self.assertRaisesRegex(ValueError, "fresh observation"):
                    self.agent.handle({"op": "act", "frame": previous["frame"],
                                       "side": "right", "press": "trigger"})
        self.input.assert_not_called()
        decide.assert_not_called()

    def test_dashboard_classified_by_decisions_blocks_pointing(self):
        self.agent.decide = Mock(return_value={"state": "steamvr_dashboard", "source": "decisions", "confidence": 0.95})
        self.mirror.request.return_value["image"] = "frame.bmp"
        observed = self.agent.handle({"op": "observe"})
        self.assertIsNone(observed["frame"])
        self.assertTrue(observed["dashboard"])
        with self.assertRaisesRegex(ValueError, "fresh observation"):
            self.agent.handle({"op": "point", "frame": observed["frame"], "pixel": [10, 20], "depth_m": 2})
        self.input.assert_not_called()

    def test_unrecognized_screen_calls_decisions_once_after_local_wait(self):
        decide = Mock(return_value={"state": "photo_editor", "source": "decisions", "confidence": 0.92})
        self.agent.decide = decide
        self.mirror.request.return_value["image"] = "frame.bmp"
        moments = iter([10.0, 10.0, 10.0, 10.0, 10.0, 10.25, 10.25, 10.5])
        self.now.side_effect = lambda: next(moments, 10.5)
        with patch("virtual_photo_agent.sleep"):
            observed = self.agent.handle({"op": "observe", "terms": ["未表示"], "timeout": 0.4})
        self.assertGreater(self.mirror.request.call_count, 1)
        self.assertFalse(observed["matched"])
        self.assertEqual(observed["screen"]["state"], "photo_editor")
        decide.assert_called_once_with("frame.bmp")

    def test_failed_decision_still_returns_the_local_observation(self):
        self.agent.decide = Mock(side_effect=ValueError("Decisions API returned HTTP 429"))
        self.mirror.request.return_value["image"] = "frame.bmp"
        observed = self.agent.handle({"op": "observe", "terms": ["オプション"]})
        self.assertEqual(observed["screen"]["state"], "unknown")
        self.assertIn("429", observed["screen"]["error"])
        self.assertTrue(observed["matched"])
        self.assertIsNotNone(observed["frame"])

    def test_action_can_require_the_observed_screen(self):
        self.ocr.return_value["lines"][0]["text"] = "最新情報とアップデート情報"
        observed = self.agent.handle({"op": "observe"})
        command = {"op": "act", "frame": observed["frame"], "side": "right", "press": "trigger"}
        with self.assertRaisesRegex(ValueError, "observed screen"):
            self.agent.handle(dict(command, expect_state="photo_editor"))
        self.input.assert_not_called()
        self.agent.handle(dict(command, expect_state="title"))
        self.input.assert_called_once()

    def test_points_at_the_ocr_line_center_without_pressing(self):
        state = self.mirror.request.return_value
        state.update(width=800, height=600, pointing={"projection": [-1, 1, -1, 1]})
        observed = self.agent.handle({"op": "observe"})
        command = {"op": "point", "frame": observed["frame"], "term": "オプション", "depth_m": 1.4}
        with patch("virtual_photo_agent.aim_at_pixel", return_value=(18.0, -3.0)) as aim:
            self.agent.handle(command)
        aim.assert_called_once_with(state["pointing"], (800, 600), (56.0, 26.0), 1.4, "right")
        self.input.assert_called_once_with(["right", "--aim", "18.0", "-3.0"])
        with self.assertRaisesRegex(ValueError, "fresh observation"):
            self.agent.handle(command)

    def test_point_rejects_missing_depth_or_ambiguous_text(self):
        self.ocr.return_value["lines"].append({"text": "オプション", "box": [0, 0, 50, 10]})
        self.mirror.request.return_value.update(width=800, height=600, pointing={"projection": [-1, 1, -1, 1]})
        observed = self.agent.handle({"op": "observe"})
        command = {"op": "point", "frame": observed["frame"], "term": "オプション"}
        with self.assertRaisesRegex(ValueError, "depth_m"):
            self.agent.handle(command)
        with self.assertRaisesRegex(ValueError, "unique OCR line"):
            self.agent.handle(dict(command, depth_m=1.4))
        self.input.assert_not_called()

    def test_points_at_a_pixel_only_while_the_game_has_focus(self):
        self.mirror.request.return_value.update(width=800, height=600, pointing={
            "projection": [-1, 1, -1, 1],
            "eye_to_tracking": [[1, 0, 0, -0.032], [0, 1, 0, 0], [0, 0, 1, 0]],
            "hands": {"left": [-0.18, -0.15, -0.3]},
        })
        observed = self.agent.handle({"op": "observe"})
        command = {"op": "point", "frame": observed["frame"], "side": "left", "pixel": [400, 300], "depth_m": 2}
        with self.assertRaisesRegex(ValueError, "unknown pointing argument"):
            self.agent.handle(dict(command, press="trigger"))
        self.mirror.request.return_value["active"] = False
        with self.assertRaisesRegex(ValueError, "lost focus"):
            self.agent.handle(command)
        self.input.assert_not_called()

        self.mirror.request.return_value["active"] = True
        observed = self.agent.handle({"op": "observe"})
        result = self.agent.handle(dict(command, frame=observed["frame"]))
        self.assertEqual(result["pixel"], [400, 300])
        self.input.assert_called_once_with(["left", "--aim", *map(str, result["aim"])])

    def test_private_runtime_must_match_running_server_and_game(self):
        with TemporaryDirectory() as temporary:
            root = Path(temporary).resolve()
            run = root / "vr"
            fields = {field: [str(run / name)] for field, name in (
                ("config", "config"), ("log", "logs"), ("external_drivers", "photohands"))}
            for paths in fields.values():
                Path(paths[0]).mkdir(parents=True)
            registry = run / "openvrpaths.vrpath"
            registry.write_text(json.dumps(fields), encoding="utf-8")
            (run / "config/steamvr.vrsettings").write_text(json.dumps({
                "steamvr": {"forcedDriver": "photohands"}, "driver_vrlink": {"enable": False},
            }), encoding="utf-8")
            (run / "logs/vrserver.txt").write_text(
                f"startup with PID=44, config={run / 'config'}, runtime=steam\nRegistered NMSPhotoHmd\n", encoding="utf-8")
            hands = run / "hands.txt"
            hands.touch()
            game = root / "test-game/Binaries/NMS.exe"
            game.parent.mkdir(parents=True)
            game.touch()
            actual = [{"ProcessName": "NMS", "Id": 55, "Path": str(game)},
                      {"ProcessName": "vrserver", "Id": 44}]
            with patch("virtual_photo_agent.processes", return_value=actual):
                self.assertEqual(verify_session(registry, game), (55, hands))
                actual[1]["Id"] = 66
                with self.assertRaisesRegex(ValueError, "did not register this virtual HMD"):
                    verify_session(registry, game)

    def test_unbounded_or_nonfinite_inputs_are_rejected(self):
        observed = self.agent.handle({"op": "observe"})
        command = {"op": "act", "frame": observed["frame"], "side": "right", "press": "trigger"}
        for extra in ({"aim": [0, float("inf")]}, {"seconds": 100}, {"joystick": [2, 0]}):
            with self.assertRaises(ValueError):
                self.agent.handle(dict(command, **extra))
        self.input.assert_not_called()
