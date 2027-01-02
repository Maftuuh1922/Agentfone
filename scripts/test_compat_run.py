"""Offline lite MCP transcripts; never launch the runtime or fetch APKs."""
import io
import json
import runpy
import unittest
from pathlib import Path
from unittest.mock import patch

exercise = runpy.run_path(str(Path(__file__).with_name("compat_run")))["exercise"]
BUTTON = {"class": "Button", "bounds": {"x": 2, "y": 4, "width": 8, "height": 6},
          "clickable": True, "enabled": True}


def result(data):
    return {"result": {"isError": False, "structuredContent": data,
                       "content": [{"type": "text", "text": json.dumps(data)}]}}


def transcript(**overrides):
    replies = {
        "initialize": {"result": {"protocolVersion": "2026-07-28"}},
        "launch_app": result({"foreground": "demo"}),
        "screenshot": {"result": {"isError": False, "content": [
            {"type": "image", "mimeType": "image/png", "data": "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII="}]}},
        "dump_ui": result({"foreground": "demo", "roots": [BUTTON]}),
        "tap": result({"target": BUTTON, "effects": {"exception": None,
                       "ui_diff": {"changed": [{"id": "score"}],
                                   "appeared": [], "disappeared": []}}}),
        "press_key": result({"foreground": None}),
        "logs": result({"logs": [], "code": [], "exception": None}),
    }
    replies.update(overrides)
    with patch("subprocess.Popen") as spawn:
        proc = spawn.return_value
        proc.stdin = io.StringIO()
        proc.stderr = io.StringIO()

        def respond():
            request = json.loads(proc.stdin.getvalue().splitlines()[-1])
            name = request["params"].get("name", request["method"])
            reply = replies[name]
            if not isinstance(reply, dict):
                reply = next(reply)
            return json.dumps({"jsonrpc": "2.0", "id": request["id"], **reply}) + "\n"

        proc.stdout.readline.side_effect = respond
        outcome = exercise("demo", "unused.apk")
        spawn.assert_called_once()
        proc.wait.assert_called_once()
        return outcome


class Compatibility(unittest.TestCase):
    def test_rpc_error(self):
        for step in ("initialize", "launch_app", "screenshot", "dump_ui", "tap", "press_key", "logs"):
            with self.subTest(step=step):
                status, reason, _ = transcript(**{step: {"error": {"code": -32602, "message": "bad params"}}})
                self.assertEqual(status, "sebagian" if step in ("tap", "press_key") else "gagal")
                self.assertIn("bad params", reason)

    def test_invalid_reply(self):
        for reply in ({}, {"result": None}, {"id": 99, "result": {"isError": False}}):
            with self.subTest(reply=reply):
                self.assertEqual(transcript(screenshot=reply)[0], "gagal")

    def test_exception_before_back(self):
        for step in ("launch_app", "tap", "press_key"):
            with self.subTest(step=step):
                reply = result({"effects": {"exception": "app stopped"}})
                status, reason, _ = transcript(**{step: reply})
                self.assertEqual(status, "gagal" if step == "launch_app" else "sebagian")
                self.assertIn("app stopped", reason)

    def test_stopped_tool_preserves_exception(self):
        stopped = {"result": {"isError": True, "structuredContent": {
            "effects": {"exception": "app stopped"}},
            "content": [{"type": "text", "text": "error"}]}}
        self.assertEqual(transcript(tap=stopped)[:2], ("sebagian", "app stopped"))

    def test_logs_exception(self):
        self.assertEqual(transcript(logs=result({"exception": "crashed"}))[:2],
                         ("gagal", "crashed"))

    def test_empty_tool_error(self):
        reply = {"result": {"isError": True, "content": [{"type": "text", "text": ""}]}}
        self.assertEqual(transcript(tap=reply)[0], "sebagian")

    def test_no_op(self):
        empty = {"ui_diff": {"appeared": [], "changed": [], "disappeared": []},
                 "code": ["onClick"], "state": [], "logs": ["clicked"], "exception": None}
        for data in ({"target": None, "effects": {"state": [{"from": 0, "to": 1}]}},
                     {"target": BUTTON}, {"target": BUTTON, "effects": empty}):
            with self.subTest(data=data):
                self.assertEqual(transcript(tap=result(data))[:2], ("sebagian", "taps=0"))

    def test_state_change_text_fallback(self):
        tap = result({"target": BUTTON, "effects": {"state": [{"from": 0, "to": 1}]}})
        del tap["result"]["structuredContent"]
        self.assertEqual(transcript(tap=tap)[:2], ("jalan penuh", "taps=1"))

    def test_structured_only_dump(self):
        dump = result({"foreground": "demo", "roots": [BUTTON]})
        del dump["result"]["content"]
        self.assertEqual(transcript(dump_ui=dump)[0], "jalan penuh")

    def test_no_controls(self):
        self.assertEqual(transcript(dump_ui=result({"foreground": "demo", "roots": []}))[:2],
                         ("sebagian", "taps=0"))

    def test_attempt_limit_includes_misses(self):
        taps = iter([result({"target": None})] * 3 + [result({"target": BUTTON,
                    "effects": {"state": [{"from": 0, "to": 1}]}})])
        outcome = transcript(dump_ui=result({"foreground": "demo", "roots": [BUTTON] * 4}), tap=taps)
        self.assertEqual(outcome[:2], ("sebagian", "taps=0"))
        self.assertEqual(len(list(taps)), 1)

    def test_unconfirmed_launch(self):
        for reply in ({"result": {}}, result({}), result({"foreground": "other"})):
            with self.subTest(reply=reply):
                self.assertEqual(transcript(launch_app=reply)[0], "gagal")

    def test_missing_image(self):
        for content in ([], [{"type": "text", "text": "{}"}],
                        [{"type": "image", "mimeType": "image/png", "data": ""}],
                        [{"type": "image", "mimeType": "image/png", "data": "AA=="}]):
            with self.subTest(content=content):
                self.assertEqual(transcript(screenshot={"result": {"content": content}})[0], "gagal")
        self.assertEqual(transcript(screenshot={"result": {}})[0], "gagal")

    def test_wrong_tree(self):
        dump = result({"foreground": "other", "roots": [BUTTON]})
        self.assertEqual(transcript(dump_ui=dump)[0], "gagal")

    def test_changed_ui(self):
        self.assertEqual(transcript()[:2], ("jalan penuh", "taps=1"))


if __name__ == "__main__":
    unittest.main()