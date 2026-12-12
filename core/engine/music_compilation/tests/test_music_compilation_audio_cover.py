#!/usr/bin/env python3
# FLOWORKOS.COM
# Contributor: floworkos@gmail.com

import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import music_compilation as compilation
import music_compilation_audio_cover as audio_cover


class MusicCompilationAudioCoverTests(unittest.TestCase):
    def test_cover_path_is_derived_from_wav_name(self):
        output = Path("/tmp/FLOWORK_MIX.wav")
        self.assertEqual(
            audio_cover.cover_output_path(output),
            Path("/tmp/FLOWORK_MIX_cover.png"),
        )

    def test_pcm_size_estimate_uses_16_bit_stereo_at_48khz(self):
        self.assertEqual(audio_cover.estimate_wav_bytes(1.0), 192044)

    def test_wav_command_encodes_pcm_without_invoking_video_renderer(self):
        tracks = compilation.make_track_ranges(
            [(Path("one.mp3"), 1.0), (Path("two.wav"), 2.0)]
        )
        command = audio_cover.build_wav_command(tracks, Path("mix.wav"))
        self.assertIn("pcm_s16le", command)
        self.assertIn("48000", command)
        self.assertIn("2", command)
        filter_graph = command[command.index("-filter_complex") + 1]
        self.assertIn("[a0][a1]concat=n=2:v=0:a=1[aout]", filter_graph)
        self.assertEqual(command[-1], "mix.wav")
        self.assertNotIn(compilation.RENDERER, command)

    def test_invalid_wav_size_duration_is_rejected(self):
        for duration in (0.0, -1.0, float("inf")):
            with self.subTest(duration=duration):
                with self.assertRaisesRegex(ValueError, "Invalid audio duration"):
                    audio_cover.estimate_wav_bytes(duration)

    def test_existing_wav_and_cover_require_replacement_confirmation(self):
        with tempfile.TemporaryDirectory() as temporary:
            output = Path(temporary) / "mix.wav"
            cover = audio_cover.cover_output_path(output)
            output.touch()
            cover.touch()
            with self.assertRaisesRegex(ValueError, "confirm replacement"):
                audio_cover.ensure_outputs_available(output, cover, False)
            audio_cover.ensure_outputs_available(output, cover, True)


if __name__ == "__main__":
    unittest.main()
