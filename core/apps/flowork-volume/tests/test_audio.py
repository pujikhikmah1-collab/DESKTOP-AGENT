import json
import subprocess
import unittest
from unittest.mock import patch

from audio import AudioController, AudioError, is_monitor_source, parse_object_list, volume_percent


class AudioParsingTests(unittest.TestCase):
    def test_parses_object_lists(self):
        self.assertEqual(parse_object_list('[{"name":"speakers"}]', "sinks"), [
            {"name": "speakers"}
        ])

    def test_rejects_malformed_object_lists(self):
        with self.assertRaisesRegex(AudioError, "invalid sinks data"):
            parse_object_list("{", "sinks")
        with self.assertRaisesRegex(AudioError, "unexpected sinks list"):
            parse_object_list(json.dumps({"name": "speakers"}), "sinks")

    def test_averages_channel_volume_percentages(self):
        self.assertEqual(
            volume_percent(
                {
                    "volume": {
                        "left": {"value_percent": "40%", "value": 26214},
                        "right": {"value_percent": "60%", "value": 39322},
                    }
                }
            ),
            50,
        )

    def test_rejects_missing_volume_channels(self):
        with self.assertRaisesRegex(AudioError, "did not report a volume"):
            volume_percent({})

    def test_filters_monitor_sources(self):
        self.assertTrue(is_monitor_source({"name": "speakers.monitor"}))
        self.assertTrue(
            is_monitor_source(
                {"name": "capture", "properties": {"device.class": "monitor"}}
            )
        )
        self.assertFalse(is_monitor_source({"name": "microphone"}))


class AudioCommandTests(unittest.TestCase):
    @patch("audio.subprocess.run")
    def test_sets_output_volume_without_a_shell(self, run):
        run.return_value = subprocess.CompletedProcess([], 0, "", "")

        AudioController().set_device_volume("output", "alsa_output.test", 73)

        self.assertEqual(
            run.call_args.args[0],
            ["pactl", "set-sink-volume", "alsa_output.test", "73%"],
        )

    @patch("audio.subprocess.run")
    def test_moves_playback_stream_to_selected_sink(self, run):
        run.return_value = subprocess.CompletedProcess([], 0, "", "")

        AudioController().move_stream("playback", 17, "alsa_output.test")

        self.assertEqual(
            run.call_args.args[0],
            ["pactl", "move-sink-input", "17", "alsa_output.test"],
        )

    @patch("audio.subprocess.run")
    def test_audio_server_errors_are_reported(self, run):
        run.return_value = subprocess.CompletedProcess([], 1, "", "server unavailable")

        with self.assertRaisesRegex(AudioError, "server unavailable"):
            AudioController().set_default_device("output", "alsa_output.test")

    def test_rejects_out_of_range_volume(self):
        with self.assertRaisesRegex(AudioError, "between 0% and 150%"):
            AudioController().set_device_volume("input", "microphone", 151)


if __name__ == "__main__":
    unittest.main()
