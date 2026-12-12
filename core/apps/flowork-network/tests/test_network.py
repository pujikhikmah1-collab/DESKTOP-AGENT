import unittest

from network import NetworkManagerError, parse_connections, split_terse_row


class TerseRowTests(unittest.TestCase):
    def test_splits_escaped_colons_and_backslashes(self):
        self.assertEqual(
            split_terse_row(r"Office\: Guest:uuid:802-11-wireless\\backup"),
            ["Office: Guest", "uuid", "802-11-wireless\\backup"],
        )

    def test_parses_active_and_inactive_profiles(self):
        profiles = (
            "Wired connection 1:ethernet-uuid:802-3-ethernet\n"
            r"Office\: Guest:wifi-uuid:802-11-wireless"
        )
        parsed = parse_connections(profiles, "wifi-uuid\n")

        self.assertEqual(
            [(item.name, item.kind, item.active) for item in parsed],
            [
                ("Wired connection 1", "802-3-ethernet", False),
                ("Office: Guest", "802-11-wireless", True),
            ],
        )

    def test_rejects_malformed_profile_rows(self):
        with self.assertRaisesRegex(
            NetworkManagerError, "unexpected connection profile"
        ):
            parse_connections("name:uuid", "")


if __name__ == "__main__":
    unittest.main()
