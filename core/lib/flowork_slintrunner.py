#!/usr/bin/env python3
"""Locate and launch the installed Flowork Slint applications."""

from __future__ import annotations

import os
import shutil
import sys
from pathlib import Path
from typing import Sequence


def flowork_root(start: str | os.PathLike[str] | None = None) -> Path:
    configured = os.environ.get("FLOWORK_OS_ROOT")
    if configured:
        return Path(configured).expanduser().resolve()

    origin = Path(start or __file__).resolve()
    for candidate in (origin, *origin.parents):
        if (candidate / "engine/flowork-slint-preview/flowork-slint-preview").is_file():
            return candidate
    installed = Path("/opt/floworkos")
    if installed.is_dir():
        return installed
    return origin.parent


def slint_binary(name: str = "flowork-slint-preview", start: str | os.PathLike[str] | None = None) -> Path | None:
    root = flowork_root(start)
    if name == "flowork-rec":
        relative_candidates = [
            "engine/flowork-rec/target/release/flowork-rec",
            "engine/flowork-rec/target/debug/flowork-rec",
        ]
        if root == Path("/opt/floworkos"):
            relative_candidates.append("bin/flowork-rec")
    elif name == "flowork-search":
        relative_candidates = [
            "apps/flowork-search/target/release/flowork-search",
            "apps/flowork-search/bin/flowork-search",
        ]
    else:
        relative_candidates = (
            "engine/flowork-slint-preview/flowork-slint-preview",
            "bin/flowork-slint-preview",
        )

    env_key = f"FLOWORK_{name.upper().replace('-', '_')}_BIN"
    configured = os.environ.get(env_key)
    candidates = ([Path(configured).expanduser()] if configured else [])
    candidates.extend(root / path for path in relative_candidates)
    if root != Path("/opt/floworkos"):
        candidates.extend(Path("/opt/floworkos") / path for path in relative_candidates)
        if name == "flowork-rec":
            candidates.append(Path("/opt/floworkos/bin/flowork-rec"))
    command = shutil.which(name)
    if command:
        candidates.append(Path(command))

    for candidate in candidates:
        if candidate.is_file() and os.access(candidate, os.X_OK):
            return candidate.resolve()
    return None


def launch_slint(
    name: str = "flowork-slint-preview",
    arguments: Sequence[str] = (),
    start: str | os.PathLike[str] | None = None,
) -> None:
    binary = slint_binary(name, start)
    if binary is None:
        print(
            f"{name}: Slint executable not found. Build or install the Flowork Slint app first.",
            file=sys.stderr,
        )
        raise SystemExit(127)
    os.execv(str(binary), [str(binary), *arguments])
