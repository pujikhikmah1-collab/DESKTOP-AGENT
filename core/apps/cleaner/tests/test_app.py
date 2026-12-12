import json
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "bin"))

from app import build_command, parse_cleaner_output, result_summary


class CleanerCommandTests(unittest.TestCase):
    def test_builds_full_mode_as_dry_run_by_default_in_ui(self):
        self.assertEqual(
            build_command("one-click", dry_run=True),
            ["/opt/floworkos/bin/f-cleaner", "--one-click", "--dry-run", "--json"],
        )

    def test_builds_copilot_mode_without_dry_run_only_when_requested(self):
        self.assertEqual(
            build_command("copilot", dry_run=False),
            ["/opt/floworkos/bin/f-cleaner", "--copilot", "--json"],
        )

    def test_rejects_unknown_mode(self):
        with self.assertRaises(ValueError):
            build_command("unknown", dry_run=True)


class CleanerOutputTests(unittest.TestCase):
    def result(self, mode="one-click", dry_run=True):
        return json.dumps(
            {
                "status": "success",
                "mode": mode,
                "dry_run": dry_run,
                "items_cleaned": 4,
                "disk_freed_mb": 12.5,
                "ram_reclaimed_mb": 0,
            }
        )

    def test_accepts_matching_dry_run_summary(self):
        result = parse_cleaner_output(self.result(), "one-click", dry_run=True)
        self.assertEqual(result["items_cleaned"], 4)

    def test_rejects_wrong_mode_or_dry_run_status(self):
        with self.assertRaises(ValueError):
            parse_cleaner_output(self.result(mode="copilot"), "one-click", dry_run=True)
        with self.assertRaises(ValueError):
            parse_cleaner_output(self.result(dry_run=False), "one-click", dry_run=True)

    def test_rejects_malformed_or_invalid_metrics(self):
        with self.assertRaises(ValueError):
            parse_cleaner_output("not-json", "one-click", dry_run=True)
        invalid = json.loads(self.result())
        invalid["items_cleaned"] = -1
        with self.assertRaises(ValueError):
            parse_cleaner_output(json.dumps(invalid), "one-click", dry_run=True)

    def test_dry_run_summary_does_not_claim_ram_was_reclaimed(self):
        result = parse_cleaner_output(self.result(), "one-click", dry_run=True)
        self.assertNotIn("RAM", result_summary(result, "Estimated candidates", dry_run=True))


if __name__ == "__main__":
    unittest.main()
