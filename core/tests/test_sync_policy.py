import os
import sys
import unittest
from importlib.machinery import SourceFileLoader
from importlib.util import module_from_spec, spec_from_loader

sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "bin"))

import flowork_sync_policy

updater_path = os.path.join(os.path.dirname(__file__), "..", "bin", "flowork-update")
updater_loader = SourceFileLoader("flowork_update", updater_path)
updater_spec = spec_from_loader("flowork_update", updater_loader)
flowork_update = module_from_spec(updater_spec)
updater_spec.loader.exec_module(flowork_update)


class SyncPolicyTests(unittest.TestCase):
    def test_allows_managed_application_and_connector_files(self):
        self.assertFalse(flowork_sync_policy.is_excluded_repo_path("core/apps/new-app/main.py"))
        self.assertTrue(flowork_sync_policy.is_safe_target("/opt/floworkos/apps/new-app/main.py"))
        self.assertTrue(flowork_sync_policy.is_safe_target("/opt/floworkos/connector-rs/src/providers.rs"))

    def test_excludes_personal_data_credentials_and_runtime_data(self):
        excluded_paths = (
            "core/screenshots/session.png",
            "core/config/user_profile.json",
            "core/connector/data/vault.json",
            "core/connector/data/vault.clean.json",
            "core/connector/config/provider_credentials.json",
            "core/apps/example/.env.production",
            "core/apps/example/credentials.json",
            "core/apps/9router/data/token.json",
            "core/apps/9router/config/auth.json",
        )
        for path in excluded_paths:
            with self.subTest(path=path):
                self.assertTrue(flowork_sync_policy.is_excluded_repo_path(path))

        self.assertFalse(
            flowork_sync_policy.is_excluded_repo_path(
                "core/engine/flowork-desktop-hub/src/main.rs"
            )
        )
        self.assertFalse(flowork_sync_policy.is_safe_target("/opt/floworkos/screenshots/session.png"))
        self.assertFalse(flowork_sync_policy.is_safe_target("/opt/floworkos/config/user_profile.json"))
        self.assertFalse(flowork_sync_policy.is_safe_target("/home/alice/Documents/notes.txt"))

    def test_excludes_local_editor_and_telegram_launchers(self):
        excluded_paths = (
            "core/apps/Telegram/Telegram",
            "core/apps/Visual Code/code",
            "core/apps/VSCode/code",
            "core/apps/VSCode-linux-x64/code",
            "core/apps/flowcode/flowcode",
            "core/apps/flowcode.desktop",
            "core/share/golden/Desktop/code.desktop",
            "core/system/applications/code.desktop",
            "skel/Desktop/code.desktop",
            "skel/Desktop/flowcode.desktop",
            "skel/.local/share/applications/com.microsoft.VSCode.desktop",
            "packages/apt-sources/sources.list.d/vscode.list",
            "core/system/bin/code",
            "core/system/bin/flowcode",
            "core/system/bin/telegram",
            "core/system/bin/bun",
            "system/bin/code",
            "system/bin/telegram",
            "system/bin/bun",
        )
        for path in excluded_paths:
            with self.subTest(path=path):
                self.assertTrue(flowork_sync_policy.is_excluded_repo_path(path))

        for target in (
            "/usr/local/bin/code",
            "/usr/local/bin/flowcode",
            "/usr/local/bin/telegram",
            "/usr/local/bin/bun",
            "/usr/share/applications/code.desktop",
            "/usr/share/applications/com.microsoft.VSCode.desktop",
            "/usr/share/applications/telegram.desktop",
        ):
            with self.subTest(target=target):
                self.assertFalse(flowork_sync_policy.is_safe_target(target))

        self.assertFalse(flowork_sync_policy.is_excluded_repo_path("core/apps/9router.desktop"))

    def test_rejects_targets_outside_managed_system_roots(self):
        for target in ("/etc/passwd", "/home/alice/Downloads/file", "/tmp/payload"):
            with self.subTest(target=target):
                self.assertFalse(flowork_sync_policy.is_safe_target(target))

    def test_rejects_escaping_symlinks(self):
        self.assertFalse(
            flowork_sync_policy.is_safe_symlink_target(
                "/opt/floworkos/bin/example",
                "../../../../etc/passwd",
            )
        )
        self.assertFalse(
            flowork_sync_policy.is_safe_symlink_target(
                "/opt/floworkos/bin/example",
                "/home/alice/Pictures/private.png",
            )
        )

    def test_manifest_validation_rejects_private_and_unmanaged_targets(self):
        invalid_manifests = (
            {
                "files": {
                    "core/config/user_profile.json": {
                        "target": "/opt/floworkos/config/user_profile.json"
                    }
                }
            },
            {
                "files": {
                    "core/apps/example/payload": {"target": "/etc/passwd"}
                }
            },
            {
                "symlinks": {
                    "core/apps/example/link": {
                        "target": "/opt/floworkos/apps/example/link",
                        "link_target": "../../../../etc/passwd",
                    }
                }
            },
        )
        for manifest in invalid_manifests:
            with self.subTest(manifest=manifest):
                with self.assertRaises(ValueError):
                    flowork_update.validate_manifest_targets(manifest)

    def test_manifest_validation_accepts_managed_paths(self):
        flowork_update.validate_manifest_targets(
            {
                "files": {
                    "core/apps/example/main.py": {
                        "target": "/opt/floworkos/apps/example/main.py"
                    }
                }
            }
        )

    def test_public_github_download_requests_do_not_add_authorization(self):
        manifest_request = flowork_update.urllib.request.Request(
            "https://raw.githubusercontent.com/owner/repo/main/manifest.json"
        )
        git_request = flowork_update.urllib.request.Request(
            "https://github.com/owner/repo.git/info/refs"
        )
        self.assertIsNone(manifest_request.get_header("Authorization"))
        self.assertIsNone(git_request.get_header("Authorization"))


if __name__ == "__main__":
    unittest.main()
