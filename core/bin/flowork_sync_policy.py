#!/usr/bin/env python3
"""Shared privacy and destination policy for Flowork publishing and OTA."""

import os
import posixpath


EXCLUDED_DIR_NAMES = {
    ".cache",
    ".git",
    ".system_generated",
    "__pycache__",
    "chats",
    "runtime",
    "target",
    "user_data",
    "user_data_chrome",
    "venv",
    ".venv",
}

EXCLUDED_FILE_NAMES = {
    ".env",
    "auth.json",
    "code.desktop",
    "com.microsoft.vscode.desktop",
    "credentials.json",
    "flowcode.desktop",
    "id_ed25519",
    "id_rsa",
    "jwt.key",
    "secrets.json",
    "token",
    "telegram.desktop",
    "user_profile.json",
    "vault.json",
    "vault.clean.json",
    "api_key.json",
    "api_keys.json",
    "api-key.json",
    "api-keys.json",
    "apikey.json",
    ".netrc",
    ".npmrc",
}

EXCLUDED_DIR_PATHS = {
    "core/apps/9router/auth",
    "core/apps/9router/credentials",
    "core/apps/9router/data",
    "core/apps/9router/secrets",
    "core/apps/9router/sessions",
    "core/apps/code",
    "core/apps/flowcode",
    "core/apps/telegram",
    "core/apps/vscode-linux-x64",
    "core/apps/visual-studio-code",
    "core/apps/visualstudio",
    "core/apps/vscode",
    "core/apps/visual code",
    "core/apps/visual studio code",
    "core/apps/visualstudiocode",
    "core/connector/auth",
    "core/connector/credentials",
    "core/connector/data",
    "core/connector/secrets",
    "core/iso-builder/output",
    "core/iso-builder/work",
    "core/screenshots",
    "iso-builder/output",
    "iso-builder/work",
}

EXCLUDED_FILE_PATHS = {
    "core/config/user_profile.json",
    "core/system/manifest.json",
    "core/system/bin/code",
    "core/system/bin/flowcode",
    "core/system/bin/telegram",
    "core/system/bin/bun",
    "system/bin/code",
    "system/bin/flowcode",
    "system/bin/telegram",
    "system/bin/bun",
    "core/share/golden/desktop/code.desktop",
    "core/apps/flowcode.desktop",
    "core/system/applications/code.desktop",
    "core/system/applications/com.microsoft.vscode.desktop",
    "core/system/applications/flowcode.desktop",
    "core/system/applications/telegram.desktop",
    "skel/desktop/code.desktop",
    "skel/desktop/flowcode.desktop",
    "skel/.local/share/applications/code.desktop",
    "skel/.local/share/applications/com.microsoft.vscode.desktop",
    "skel/.local/share/applications/flowcode.desktop",
    "skel/.local/share/applications/telegram.desktop",
    "packages/apt-sources/sources.list.d/vscode.list",
    "core/packages/apt-sources/sources.list.d/vscode.list",
    "system/lightdm/lightdm.conf",
}

EXCLUDED_SUFFIXES = (
    ".db",
    ".db-shm",
    ".db-wal",
    ".key",
    ".log",
    ".pem",
    ".pfx",
    ".pid",
    ".pyc",
    ".pyo",
    ".sock",
    ".sqlite",
    ".sqlite3",
    ".tmp",
    ".secret",
    ".credentials",
)

SAFE_TARGET_PREFIXES = (
    "/opt/floworkos/",
    "/usr/local/bin/",
    "/etc/skel/",
    "/etc/systemd/system/",
    "/etc/systemd/user/",
    "/etc/xdg/autostart/",
    "/etc/sudoers.d/",
    "/etc/polkit-1/rules.d/",
    "/etc/opt/",
    "/etc/tmpfiles.d/",
    "/usr/share/applications/",
    "/etc/calamares/",
    "/etc/sysctl.d/",
    "/usr/share/desktop-directories/",
    "/usr/share/pixmaps/",
    "/usr/share/xsessions/",
    "/etc/lightdm/",
    "/etc/NetworkManager/",
    "/etc/pulse/",
    "/etc/X11/xorg.conf.d/",
)


def normalize_repo_path(path):
    """Return a normalized repository-relative POSIX path, or empty on escape."""
    normalized = posixpath.normpath(str(path).replace("\\", "/"))
    if normalized in ("", ".") or normalized.startswith("/") or normalized == ".." or normalized.startswith("../"):
        return ""
    return normalized


def is_excluded_repo_path(path):
    """Exclude private/runtime content regardless of Git ignore configuration."""
    rel_path = normalize_repo_path(path)
    if not rel_path:
        return True

    parts = rel_path.split("/")
    lower_parts = [part.lower() for part in parts]
    if any(part in EXCLUDED_DIR_NAMES for part in lower_parts[:-1]):
        return True

    lower_path = "/".join(lower_parts)
    if lower_path in EXCLUDED_FILE_PATHS or lower_path in EXCLUDED_DIR_PATHS:
        return True
    if any(lower_path.startswith(prefix + "/") for prefix in EXCLUDED_DIR_PATHS):
        return True

    basename = lower_parts[-1]
    if basename in EXCLUDED_FILE_NAMES or (basename.startswith(".env.") and basename != ".env.example"):
        return True
    if basename.endswith((".json", ".yaml", ".yml", ".toml", ".conf", ".ini", ".env", ".txt")) and any(
        marker in basename
        for marker in (
            "credential",
            "secret",
            "api_key",
            "api-key",
            "apikey",
            "access_token",
            "refresh_token",
            "password",
            "token",
        )
    ):
        return True
    if ".pre-" in basename or basename.endswith((".backup", ".bak", ".orig", ".old", "~")):
        return True
    if basename.endswith((".pub", ".key")) and basename.startswith(("id_rsa", "id_ed25519")):
        return True
    if basename.endswith(EXCLUDED_SUFFIXES):
        return True
    return False


def is_safe_target(target):
    """Allow OTA only to Flowork-managed system destinations, never user homes."""
    if not isinstance(target, str) or not target.startswith("/") or "\x00" in target:
        return False
    normalized = posixpath.normpath(target)
    if normalized != target.rstrip("/") and target != "/":
        return False
    if normalized in {
        "/usr/local/bin/code",
        "/usr/local/bin/flowcode",
        "/usr/local/bin/telegram",
        "/usr/local/bin/bun",
        "/usr/share/applications/code.desktop",
        "/usr/share/applications/com.microsoft.VSCode.desktop",
        "/usr/share/applications/flowcode.desktop",
        "/usr/share/applications/telegram.desktop",
    }:
        return False
    if normalized == "/home" or normalized.startswith("/home/"):
        return False
    target_parts = [part.lower() for part in normalized.split("/") if part]
    if any(part in EXCLUDED_DIR_NAMES for part in target_parts[:-1]):
        return False
    target_basename = target_parts[-1] if target_parts else ""
    if (
        target_basename in EXCLUDED_FILE_NAMES
        or (target_basename.startswith(".env.") and target_basename != ".env.example")
        or target_basename.endswith(EXCLUDED_SUFFIXES)
    ):
        return False
    if not any(normalized.startswith(prefix) for prefix in SAFE_TARGET_PREFIXES):
        return False
    if normalized == "/etc/lightdm/lightdm.conf":
        return False

    if normalized.startswith("/opt/floworkos/"):
        rel_path = "core/" + normalized[len("/opt/floworkos/"):]
        return not is_excluded_repo_path(rel_path)
    return True


def is_safe_symlink_target(target, link_target):
    """Reject symlinks that escape managed roots or point into private locations."""
    if not isinstance(link_target, str) or not link_target or "\x00" in link_target:
        return False
    if os.path.isabs(link_target):
        return is_safe_target(link_target)
    resolved = posixpath.normpath(posixpath.join(posixpath.dirname(target), link_target))
    return is_safe_target(resolved)
