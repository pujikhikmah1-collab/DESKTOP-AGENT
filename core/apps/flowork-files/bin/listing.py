"""Simple local folder listing for Flowork Files."""

from pathlib import Path


def list_directory(directory: Path) -> list[Path]:
    path = Path(directory).expanduser().resolve(strict=True)
    if not path.is_dir():
        raise NotADirectoryError(path)

    entries = [entry for entry in path.iterdir() if not entry.name.startswith(".")]
    return sorted(
        entries,
        key=lambda entry: (not entry.is_dir(), entry.name.casefold()),
    )
