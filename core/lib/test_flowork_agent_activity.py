import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "theme"))
import flowork_neural_bridge
from flowork_agent_runner import (
    ACTIVITY_FEED_LIMIT,
    FloworkAgentRunner,
    _safe_activity_lines,
    _tool_activity_payload,
    _update_activity_feed,
)


class ToolActivityPayloadTests(unittest.TestCase):
    def test_replace_preview_is_classified_and_secrets_are_redacted(self):
        payload = _tool_activity_payload(
            {
                "tool_name": "replace_file_content",
                "parameters": {
                    "file_path": "/workspace/settings.py",
                    "target": "api_key = old-secret-value",
                    "replacement": "api_key = new-secret-value",
                },
            },
            "running",
        )

        self.assertEqual(payload["action"], "REPLACE")
        self.assertEqual(payload["morphology"], "morph-diff")
        self.assertEqual(payload["command"], "settings.py")
        self.assertEqual(payload["logs"], ["- api_key = [REDACTED]", "+ api_key = [REDACTED]"])

    def test_read_preview_comes_from_the_tool_result_and_is_bounded(self):
        payload = _tool_activity_payload(
            {
                "tool_name": "view_file",
                "parameters": {"AbsolutePath": "/workspace/main.rs"},
            },
            "done",
            {
                "type": "tool_result",
                "content": [{"type": "text", "text": "fn main() {}\nlet a = 1;\nlet b = 2;\nlet c = 3;"}],
            },
        )

        self.assertEqual(payload["action"], "READ")
        self.assertEqual(payload["morphology"], "morph-laser")
        self.assertEqual(payload["command"], "main.rs")
        self.assertEqual(payload["agent_activity"]["file_path"], "/workspace/main.rs")
        self.assertEqual(
            payload["logs"],
            ["fn main() {}", "let a = 1;", "let b = 2;", "let c = 3;"],
        )
        self.assertEqual(payload["agent_activity"]["status"], "done")

    def test_edit_preview_keeps_code_indentation_and_redacts_values(self):
        payload = _tool_activity_payload(
            {
                "tool_name": "write_file",
                "parameters": {
                    "file_path": "/workspace/app.py",
                    "content": "def run():\n    api_key = hidden-secret\n    return True",
                },
            },
            "running",
        )

        self.assertEqual(
            payload["agent_activity"]["logs"],
            [
                "+ def run():",
                "+     api_key = [REDACTED]",
                "+     return True",
            ],
        )

    def test_patch_preview_shows_only_removed_and_added_code(self):
        payload = _tool_activity_payload(
            {
                "tool_name": "apply_patch",
                "parameters": {
                    "file_path": "/workspace/app.py",
                    "patch": (
                        "*** Begin Patch\n"
                        "*** Update File: app.py\n"
                        "@@ -1 +1 @@\n"
                        "-return False\n"
                        "+return True\n"
                        "*** End Patch"
                    ),
                },
            },
            "running",
        )

        self.assertEqual(payload["action"], "REPLACE")
        self.assertEqual(payload["agent_activity"]["logs"], ["- return False", "+ return True"])

    def test_last_activity_survives_idle_neural_state_updates(self):
        tool_event = {
            "type": "tool_use",
            "tool_name": "view_file",
            "parameters": {"file_path": "/workspace/main.rs"},
        }
        tool_result = {
            "type": "tool_result",
            "output": "fn main() {\n    println!(\"ready\");\n}",
        }

        with tempfile.TemporaryDirectory() as directory:
            state_path = Path(directory) / "neural-state.json"
            with patch.object(flowork_neural_bridge, "STATE_FILE", str(state_path)):
                runner = FloworkAgentRunner()
                runner.begin_tool_activity(tool_event)
                runner.complete_tool_activity(tool_result)
                self.assertTrue(flowork_neural_bridge.set_neural_state("idle", status="idle"))

            state = json.loads(state_path.read_text(encoding="utf-8"))
            self.assertEqual(state["state"], "idle")
            self.assertEqual(state["agent_activity"]["status"], "done")
            self.assertEqual(len(state["activity_feed"]), 1)
            self.assertEqual(state["activity_feed"][0]["file_path"], "/workspace/main.rs")
            self.assertEqual(
                state["agent_activity"]["logs"],
                ['fn main() {', '    println!("ready");', "}"],
            )

    def test_screenshot_running_state_uses_camera_activity(self):
        payload = _tool_activity_payload(
            {
                "tool_name": "take_screenshot",
                "parameters": {"target": "active"},
            },
            "running",
        )

        self.assertEqual(payload["action"], "SCREENSHOT")
        self.assertEqual(payload["morphology"], "morph-camera")
        self.assertEqual(payload["logs"], ["CAPTURING ACTIVE"])
        self.assertEqual(payload["status"], "running")

    def test_activity_feed_retains_recent_history_and_updates_completion(self):
        feed = []
        for index in range(ACTIVITY_FEED_LIMIT + 2):
            event = {
                "tool_name": "view_file",
                "parameters": {"file_path": f"/workspace/file-{index}.rs"},
            }
            running = _tool_activity_payload(event, "running")
            feed = _update_activity_feed(feed, running["agent_activity"], "running")
            completed = _tool_activity_payload(
                event,
                "done",
                {"type": "tool_result", "content": f"fn file_{index}() {{}}"},
            )
            feed = _update_activity_feed(feed, completed["agent_activity"], "done")

        self.assertEqual(len(feed), ACTIVITY_FEED_LIMIT)
        self.assertEqual(
            [activity["file_path"] for activity in feed],
            [
                f"/workspace/file-{index}.rs"
                for index in range(ACTIVITY_FEED_LIMIT + 1, 1, -1)
            ],
        )
        self.assertTrue(all(activity["status"] == "done" for activity in feed))

    def test_neural_bridge_preserves_activity_history(self):
        activity_feed = [{"timestamp": index} for index in range(ACTIVITY_FEED_LIMIT + 3)]

        with tempfile.TemporaryDirectory() as directory:
            state_path = Path(directory) / "neural-state.json"
            with patch.object(flowork_neural_bridge, "STATE_FILE", str(state_path)):
                self.assertTrue(
                    flowork_neural_bridge.set_neural_state(
                        "idle",
                        activity_feed=activity_feed,
                    )
                )

            state = json.loads(state_path.read_text(encoding="utf-8"))

        self.assertEqual(len(state["activity_feed"]), ACTIVITY_FEED_LIMIT)
        self.assertEqual(state["activity_feed"][0]["timestamp"], 0)
        self.assertEqual(
            state["activity_feed"][-1]["timestamp"],
            ACTIVITY_FEED_LIMIT - 1,
        )

    def test_json_and_bearer_secrets_are_redacted_from_previews(self):
        test_token = "ghp_" + ("x" * 32)
        self.assertEqual(
            _safe_activity_lines(
                f'{{"api_key": "hidden-secret", "token": "{test_token}"}}'
            ),
            ['{"api_key": "[REDACTED]", "token": "[REDACTED]"}'],
        )
        self.assertEqual(
            _safe_activity_lines("Authorization: Bearer sensitive-value"),
            ["Authorization: Bearer [REDACTED]"],
        )


if __name__ == "__main__":
    unittest.main()
