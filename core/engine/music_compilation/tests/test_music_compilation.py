#!/usr/bin/env python3
# FLOWORKOS.COM
# Contributor: floworkos@gmail.com

import random
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import music_compilation as compilation


class MusicCompilationTests(unittest.TestCase):
    def test_title_normalization_removes_extension_and_collapses_separators(self):
        self.assertEqual(
            compilation.normalize_title("CINTA_KARNA-CINTA.WAV"),
            "CINTA KARNA CINTA",
        )

    def test_timeline_ranges_accumulate_and_switch_to_hours_when_needed(self):
        tracks = compilation.make_track_ranges(
            [(Path("one.mp3"), 90.0), (Path("two.wav"), 3720.0)]
        )
        self.assertEqual(compilation.track_range(tracks[0]), "00:00 - 01:30")
        self.assertEqual(compilation.track_range(tracks[1]), "01:30 - 01:03:30")

    def test_audio_concat_filter_normalizes_each_track_and_preserves_order(self):
        graph = compilation.build_concat_filter(3)
        self.assertIn("[0:a:0]aresample=48000", graph)
        self.assertIn("[1:a:0]aresample=48000", graph)
        self.assertIn("[2:a:0]aresample=48000", graph)
        self.assertIn("[a0][a1][a2]concat=n=3:v=0:a=1[aout]", graph)

    def test_random_selection_returns_fifteen_distinct_tracks(self):
        files = [Path(f"track_{index:03d}.mp3") for index in range(25)]
        selected = compilation.select_random_tracks(files, random.Random(7))
        self.assertEqual(len(selected), 15)
        self.assertEqual(len(set(selected)), 15)

    def test_tracklist_keeps_all_titles_and_boundaries(self):
        tracks = compilation.make_track_ranges(
            [(Path("CINTA-KARNA-CINTA.mp3"), 75.0), (Path("LAGU_DUA.wav"), 80.0)]
        )
        result = compilation.tracklist_text(tracks)
        self.assertIn("00:00 - 01:15  CINTA KARNA CINTA", result)
        self.assertIn("01:15 - 02:35  LAGU DUA", result)

    def test_ffmetadata_contains_chapter_boundaries_and_titles(self):
        tracks = compilation.make_track_ranges(
            [(Path("CINTA-KARNA-CINTA.mp3"), 75.0), (Path("LAGU_DUA.wav"), 80.0)]
        )
        with tempfile.TemporaryDirectory() as temporary:
            metadata = Path(temporary) / "chapters.ffmeta"
            compilation.write_ffmetadata(metadata, tracks)
            content = metadata.read_text(encoding="utf-8")
        self.assertEqual(content.count("[CHAPTER]"), 2)
        self.assertIn("START=0\nEND=75000\ntitle=CINTA KARNA CINTA", content)
        self.assertIn("START=75000\nEND=155000\ntitle=LAGU DUA", content)

    def test_existing_outputs_require_confirmation(self):
        with tempfile.TemporaryDirectory() as temporary:
            output = Path(temporary) / "mix.mp4"
            tracklist = output.with_suffix(".txt")
            output.touch()
            tracklist.touch()
            with self.assertRaisesRegex(ValueError, "confirm replacement"):
                compilation.ensure_outputs_available(output, False)
            self.assertEqual(compilation.ensure_outputs_available(output, True), tracklist)

    def test_scan_skips_hidden_files_and_non_audio(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            (root / "CINTA-KARNA-CINTA.MP3").touch()
            (root / "cover.png").touch()
            hidden = root / ".cache"
            hidden.mkdir()
            (hidden / "hidden.wav").touch()
            self.assertEqual(
                compilation.scan_audio_files(root),
                [root / "CINTA-KARNA-CINTA.MP3"],
            )


if __name__ == "__main__":
    unittest.main()
