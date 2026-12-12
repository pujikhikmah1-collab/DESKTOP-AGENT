import os
from pathlib import Path
import unittest
from unittest.mock import patch

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from PyQt6.QtCore import Qt
from PyQt6.QtWidgets import QApplication, QScrollArea

import app as app_module
from audio import AudioController, AudioState


class ScrollAreaTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.application = QApplication.instance() or QApplication([])

    def test_long_playback_list_has_a_visible_scrollbar_and_scroll_range(self):
        source_root = Path(__file__).resolve().parents[3]
        background = source_root / "assets" / "flowork-glass-background.png"
        device = {
            "index": 1,
            "name": "alsa_output.test",
            "description": "Test speakers",
            "volume": {"front-left": {"value_percent": "50%", "value": 32768}},
            "mute": False,
            "ports": [],
        }
        source = {
            "index": 2,
            "name": "alsa_input.test",
            "description": "Test microphone",
            "volume": {"front-left": {"value_percent": "50%", "value": 32768}},
            "mute": False,
            "ports": [],
        }
        streams = [
            {
                "index": index,
                "sink": 1,
                "volume": {"front-left": {"value_percent": "50%", "value": 32768}},
                "mute": False,
                "properties": {"application.name": f"Test app {index}"},
            }
            for index in range(12)
        ]
        state = AudioState(
            sinks=[device],
            sources=[source],
            playback_streams=streams,
            recording_streams=[],
            default_sink=device["name"],
            default_source=source["name"],
        )

        with (
            patch.object(app_module, "APP_BACKGROUND", background),
            patch.object(AudioController, "snapshot", return_value=state),
        ):
            window = app_module.AudioWindow()
            window.refresh_timer.stop()
            window.show()
            self.application.processEvents()
            self.assertEqual(
                [
                    window.tabs.tabText(index)
                    for index in range(window.tabs.count())
                ],
                ["Playback", "Recording", "Output Devices", "Input Devices"],
            )
            scroll = window.findChild(QScrollArea, "playbackScrollArea")
            self.assertIsNotNone(scroll)
            self.assertEqual(
                scroll.verticalScrollBarPolicy(),
                Qt.ScrollBarPolicy.ScrollBarAlwaysOn,
            )
            self.assertGreater(scroll.verticalScrollBar().maximum(), 0)
            window.close()
            self.application.processEvents()


if __name__ == "__main__":
    unittest.main()
