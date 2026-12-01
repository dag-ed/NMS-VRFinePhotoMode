import json
from unittest import TestCase
from unittest.mock import Mock, patch

from decisions_client import DecisionsClient
from openai_credentials import decode_key, worker_environment
from screen_recognition import recognize


class ScreenClassificationTests(TestCase):
    def test_shared_photo_footer_cannot_distinguish_movement_from_editing(self):
        lines = [{"text": "フォトモードを終了"}]
        self.assertEqual(recognize(lines, "frame.bmp"), {"state": "unknown", "source": "ocr"})

    def test_single_mission_marker_cannot_distinguish_gameplay_from_pause(self):
        lines = [{"text": "サブミッション"}]
        self.assertEqual(recognize(lines, "frame.bmp")["state"], "unknown")
        lines.append({"text": "メインミッション"})
        self.assertEqual(recognize(lines, "frame.bmp")["state"], "game_pause_menu")


class DecisionsClientTests(TestCase):
    def setUp(self):
        connection = patch("decisions_client.http.client.HTTPSConnection")
        self.https = connection.start().return_value
        self.addCleanup(connection.stop)
        key = patch("decisions_client.configured_key", return_value="test-credential")
        self.key = key.start()
        self.addCleanup(key.stop)
        image = patch("decisions_client.image_url", return_value="data:image/png;base64,fixture")
        image.start()
        self.addCleanup(image.stop)
        self.client = DecisionsClient()
        self.addCleanup(self.client.close)
        self.response = Mock(status=200)
        self.https.getresponse.return_value = self.response

    def test_sends_fixed_choices_and_returns_confidence(self):
        self.key.assert_not_called()
        self.response.read.return_value = json.dumps({"answers": [
            {"name": "screen", "type": "choice", "choice": "photo_editor", "confidence": 0.8}
        ]}).encode()
        result = self.client.classify("frame.bmp")
        method, route, raw, _ = self.https.request.call_args.args
        request = json.loads(raw)
        self.assertEqual((method, route, request["model"]), ("POST", "/v1/decisions", "gpt-6-luna"))
        self.assertEqual(request["input"][0]["content"][0]["type"], "input_image")
        self.assertEqual(request["questions"][0]["type"], "choice")
        self.assertEqual((result["state"], result["confidence"]), ("photo_editor", 0.8))

    def test_rejects_unrecognized_choice_and_does_not_include_remote_body_in_errors(self):
        self.response.read.return_value = json.dumps({"answers": [
            {"name": "screen", "type": "choice", "choice": "run_program", "confidence": 0.8}
        ]}).encode()
        with self.assertRaisesRegex(ValueError, "recognized screen decision"):
            self.client.classify("frame.bmp")
        self.response.status = 403
        self.response.read.return_value = b"private error details"
        with self.assertRaises(ValueError) as caught:
            self.client.classify("frame.bmp")
        self.assertEqual(str(caught.exception), "Decisions API returned HTTP 403")

    def test_low_confidence_choice_is_not_actionable(self):
        self.response.read.return_value = json.dumps({"answers": [
            {"name": "screen", "type": "choice", "choice": "photo_move", "confidence": 0.38}
        ]}).encode()
        result = self.client.classify("frame.bmp")
        self.assertEqual((result["state"], result["candidate_state"], result["confidence"]),
                         ("unknown", "photo_move", 0.38))

    def test_timeout_closes_the_connection_without_retrying(self):
        self.https.getresponse.side_effect = TimeoutError
        with self.assertRaisesRegex(ValueError, "timed out"):
            self.client.classify("frame.bmp")
        self.https.close.assert_called_once()
        self.https.request.assert_called_once()

    def test_local_workers_do_not_get_the_credential(self):
        self.assertEqual(worker_environment({"Path": "bin", "OpenAI_API_KEY": "test-credential"}), {"Path": "bin"})
        self.assertEqual(decode_key("test-credential".encode("utf-16-le")), "test-credential")
