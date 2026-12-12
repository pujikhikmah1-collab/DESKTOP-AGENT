#!/usr/bin/env python3
# FLOWORKOS.COM
# Contributor: floworkos@gmail.com
"""Create a 15-track PCM WAV compilation and a static 4K cover tracklist."""

from datetime import datetime
import argparse
import json
import math
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

import music_compilation as shared

IDENTIFY = "/usr/bin/identify"
SAMPLE_RATE = 48000
CHANNELS = 2
BITS_PER_SAMPLE = 16
WAV_HEADER_BYTES = 44


def cover_output_path(output: Path) -> Path:
    return output.with_name(f"{output.stem}_cover.png")


def estimate_wav_bytes(duration: float) -> int:
    if not math.isfinite(duration) or duration <= 0:
        raise ValueError(f"Invalid audio duration for WAV size estimate: {duration}")
    bytes_per_second = SAMPLE_RATE * CHANNELS * BITS_PER_SAMPLE // 8
    return math.ceil(duration * bytes_per_second) + WAV_HEADER_BYTES


def format_size(size: int) -> str:
    if size >= 1024**3:
        return f"{size / 1024**3:.2f} GiB"
    return f"{size / 1024**2:.1f} MiB"


def build_wav_command(tracks: list[shared.Track], output: Path) -> list[str]:
    command = [shared.FFMPEG, "-hide_banner", "-loglevel", "warning", "-nostdin", "-y"]
    for track in tracks:
        command.extend(["-i", str(track.path)])
    command.extend(
        [
            "-filter_complex",
            shared.build_concat_filter(len(tracks)),
            "-map",
            "[aout]",
            "-map_metadata",
            "-1",
            "-c:a",
            "pcm_s16le",
            "-ar",
            str(SAMPLE_RATE),
            "-ac",
            str(CHANNELS),
            "-metadata",
            "title=FLOWORK MUSIC COMPILATION",
            str(output),
        ]
    )
    return command


def ensure_render_tools() -> None:
    required = (shared.CONVERT, shared.FONT, shared.FFMPEG, shared.FFPROBE, IDENTIFY)
    missing = [tool for tool in required if not Path(tool).is_file()]
    if missing:
        raise RuntimeError("Required audio-cover tools are missing: " + ", ".join(missing))


def ensure_gui_tools() -> None:
    ensure_render_tools()
    missing = [
        tool
        for tool in (shared.ZENITY, shared.ALACRITTY)
        if not Path(tool).is_file()
    ]
    if missing:
        raise RuntimeError("Required audio-cover tools are missing: " + ", ".join(missing))


def ensure_outputs_available(
    output: Path,
    cover_output: Path,
    overwrite_confirmed: bool,
) -> None:
    destinations = (output, cover_output)
    invalid = [path for path in destinations if path.exists() and not path.is_file()]
    if invalid:
        raise ValueError("Output path is not a regular file: " + ", ".join(map(str, invalid)))
    existing = [path for path in destinations if path.exists()]
    if existing and not overwrite_confirmed:
        raise ValueError(
            "Output already exists; confirm replacement in the Menu 9 wizard: "
            + ", ".join(map(str, existing))
        )


def ensure_disk_space(output_parent: Path, estimated_size: int) -> None:
    temporary_parent = Path(tempfile.gettempdir())
    temporary_free = shutil.disk_usage(temporary_parent).free
    output_free = shutil.disk_usage(output_parent).free
    margin = 64 * 1024**2
    same_device = os.stat(temporary_parent).st_dev == os.stat(output_parent).st_dev
    if same_device:
        required = 2 * estimated_size + margin
        if temporary_free < required:
            raise RuntimeError(
                f"Not enough free space for the WAV and safe output staging: "
                f"need {format_size(required)}, have {format_size(temporary_free)}."
            )
        return
    required = estimated_size + margin
    if temporary_free < required:
        raise RuntimeError(
            f"Not enough temporary space for the WAV: need {format_size(required)}, "
            f"have {format_size(temporary_free)}."
        )
    if output_free < required:
        raise RuntimeError(
            f"Not enough space in the output folder: need {format_size(required)}, "
            f"have {format_size(output_free)}."
        )


def verify_wav(path: Path) -> tuple[float, int, int]:
    result = subprocess.run(
        [
            shared.FFPROBE,
            "-v",
            "error",
            "-show_entries",
            "stream=codec_type,codec_name,sample_rate,channels:format=duration",
            "-of",
            "json",
            str(path),
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    if result.returncode:
        raise RuntimeError(result.stderr.strip() or "Unable to verify the generated WAV.")
    try:
        metadata = json.loads(result.stdout)
        audio = next(
            stream for stream in metadata["streams"] if stream["codec_type"] == "audio"
        )
        duration = float(metadata["format"]["duration"])
        sample_rate = int(audio["sample_rate"])
        channels = int(audio["channels"])
    except (KeyError, StopIteration, ValueError, json.JSONDecodeError) as error:
        raise RuntimeError("Generated WAV is missing required audio metadata.") from error
    if audio.get("codec_name") != "pcm_s16le":
        raise RuntimeError(f"Expected PCM 16-bit WAV, got {audio.get('codec_name')}.")
    if sample_rate != SAMPLE_RATE or channels != CHANNELS:
        raise RuntimeError(
            f"Expected {SAMPLE_RATE} Hz stereo WAV, got {sample_rate} Hz/{channels} channels."
        )
    if not math.isfinite(duration) or duration <= 0:
        raise RuntimeError("Generated WAV has no valid audio duration.")
    return duration, sample_rate, channels


def verify_cover(path: Path) -> tuple[int, int]:
    result = subprocess.run(
        [IDENTIFY, "-format", "%w %h", str(path)],
        capture_output=True,
        text=True,
        check=False,
    )
    if result.returncode:
        raise RuntimeError(result.stderr.strip() or "Unable to verify the generated cover.")
    try:
        width, height = (int(value) for value in result.stdout.split())
    except (TypeError, ValueError) as error:
        raise RuntimeError("Generated cover has invalid image dimensions.") from error
    if (width, height) != (3840, 2160):
        raise RuntimeError(f"Expected 3840x2160 cover, got {width}x{height}.")
    return width, height


def install_output_pair(
    staged_wav: Path,
    staged_cover: Path,
    output: Path,
    cover_output: Path,
) -> None:
    staged_outputs: list[Path] = []
    try:
        for source, destination in ((staged_wav, output), (staged_cover, cover_output)):
            with tempfile.NamedTemporaryFile(
                prefix=".flowork_music_audio_cover_",
                suffix=destination.suffix,
                dir=destination.parent,
                delete=False,
            ) as staged_file:
                temporary_output = Path(staged_file.name)
            staged_outputs.append(temporary_output)
            shutil.copyfile(source, temporary_output)
        os.replace(staged_outputs[0], output)
        os.replace(staged_outputs[1], cover_output)
    finally:
        for path in staged_outputs:
            path.unlink(missing_ok=True)


def render_audio_cover(
    cover: Path,
    output: Path,
    songs: list[Path],
    overwrite_confirmed: bool = False,
) -> Path:
    ensure_render_tools()
    if len(songs) != shared.TRACK_COUNT:
        raise ValueError(
            f"Exactly {shared.TRACK_COUNT} songs are required; got {len(songs)}."
        )
    cover = cover.expanduser().resolve()
    output = output.expanduser().resolve()
    cover_output = cover_output_path(output)
    ensure_outputs_available(output, cover_output, overwrite_confirmed)
    if not cover.is_file():
        raise ValueError(f"Cover image does not exist: {cover}")
    missing = [path for path in songs if not path.is_file()]
    if missing:
        raise ValueError(f"Song file is missing: {missing[0]}")
    if output.suffix.casefold() != ".wav":
        raise ValueError("The output filename must end in .wav.")
    output.parent.mkdir(parents=True, exist_ok=True)

    tracks = shared.measure_tracks(songs)
    estimated_size = estimate_wav_bytes(tracks[-1].end)
    ensure_disk_space(output.parent, estimated_size)
    print(f"Preparing {len(tracks)} tracks; estimated WAV size: {format_size(estimated_size)}")
    for index, track in enumerate(tracks, start=1):
        print(f"{index:02d}. {shared.track_range(track)}  {track.title}")

    with tempfile.TemporaryDirectory(prefix="flowork_music_audio_cover_") as temporary:
        work = Path(temporary)
        staged_wav = work / "compilation.wav"
        staged_cover = work / "cover_tracklist.png"
        shared.create_tracklist_cover(cover, tracks, staged_cover)
        shared.run_checked(build_wav_command(tracks, staged_wav), "Creating the PCM WAV")
        duration, sample_rate, channels = verify_wav(staged_wav)
        width, height = verify_cover(staged_cover)
        install_output_pair(staged_wav, staged_cover, output, cover_output)

    print(
        f"\nVerified: {width}x{height} cover, PCM 16-bit, "
        f"{sample_rate} Hz, {channels} channels, {shared.format_timestamp(duration)}"
    )
    print(f"WAV: {output}")
    print(f"Cover: {cover_output}")
    return output


def run_wizard() -> int:
    ensure_gui_tools()
    folder_name = shared.dialog(
        "file-selection",
        "--title=Choose the folder containing your songs",
        "--directory",
    )
    if folder_name.returncode == 1:
        return 0
    if folder_name.returncode:
        raise RuntimeError(folder_name.stderr.strip() or "Unable to choose the music folder.")

    files = shared.scan_audio_files(Path(folder_name.stdout.rstrip("\n")))
    if len(files) < shared.TRACK_COUNT:
        raise ValueError(
            f"Found {len(files)} supported songs. Choose a folder with at least "
            f"{shared.TRACK_COUNT}."
        )
    print(f"Found {len(files)} supported audio files.")
    tracks = shared.choose_tracks(files)
    if tracks is None:
        return 0

    cover_name = shared.choose_file(
        "Choose the compilation cover",
        f"--file-filter={shared.IMAGE_FILTER}",
        "--file-filter=All files | *",
    )
    if cover_name is None:
        return 0

    output_dir = Path.home() / "Music" / "Flowork WAV Compilations"
    output_dir.mkdir(parents=True, exist_ok=True)
    default_output = output_dir / f"FLOWORK_MIX_{datetime.now():%Y%m%d_%H%M%S}.wav"
    output_name = shared.choose_file(
        "Choose the final WAV location",
        "--save",
        f"--filename={default_output}",
        "--file-filter=WAV audio | *.wav",
    )
    if output_name is None:
        return 0
    output = Path(output_name).expanduser()
    if output.suffix.casefold() != ".wav":
        output = Path(f"{output}.wav")
    cover_output = cover_output_path(output)
    invalid = [path for path in (output, cover_output) if path.exists() and not path.is_file()]
    if invalid:
        raise ValueError("Output path is not a regular file: " + ", ".join(map(str, invalid)))
    existing = [path for path in (output, cover_output) if path.exists()]
    overwrite_confirmed = False
    if existing:
        result = shared.dialog(
            "question",
            f"--text=These output files already exist and will be replaced:\n"
            f"{chr(10).join(map(str, existing))}\nContinue?",
            "--ok-label=Replace outputs",
            "--cancel-label=Cancel",
        )
        if result.returncode != 0:
            return 0 if result.returncode == 1 else 1
        overwrite_confirmed = True

    estimated_size = estimate_wav_bytes(tracks[-1].end)
    output.parent.mkdir(parents=True, exist_ok=True)
    ensure_disk_space(output.parent, estimated_size)
    result = shared.dialog(
        "question",
        f"--text=Create an uncompressed 48 kHz stereo WAV "
        f"(approximately {format_size(estimated_size)}) and a 3840x2160 PNG cover?\n\n"
        f"WAV: {output}\nCover: {cover_output}",
        "--width=700",
        "--ok-label=Create WAV + cover",
        "--cancel-label=Cancel",
    )
    if result.returncode != 0:
        return 0 if result.returncode == 1 else 1

    command = [
        shared.ALACRITTY,
        "--title",
        "Flowork WAV and Cover",
        "--hold",
        "-e",
        sys.executable,
        str(Path(__file__).resolve()),
        "--render",
        "--cover",
        cover_name,
        "--output",
        str(output),
    ]
    if overwrite_confirmed:
        command.append("--overwrite-confirmed")
    for track in tracks:
        command.extend(["--song", str(track.path)])
    try:
        subprocess.Popen(command, start_new_session=True)
    except OSError as error:
        raise RuntimeError(f"Unable to open the audio-cover terminal: {error}") from error
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--render", action="store_true", help=argparse.SUPPRESS)
    parser.add_argument("--cover", type=Path)
    parser.add_argument("--output", type=Path)
    parser.add_argument("--song", action="append", type=Path, default=[])
    parser.add_argument("--overwrite-confirmed", action="store_true", help=argparse.SUPPRESS)
    args = parser.parse_args(argv)
    try:
        if args.render:
            if args.cover is None or args.output is None:
                parser.error("--render requires --cover and --output.")
            render_audio_cover(args.cover, args.output, args.song, args.overwrite_confirmed)
            return 0
        if args.cover or args.output or args.song:
            parser.error("--cover, --output, and --song are only used with --render.")
        return run_wizard()
    except (OSError, RuntimeError, ValueError) as error:
        if args.render:
            print(f"ERROR: {error}", file=sys.stderr)
            return 1
        shared.show_error(str(error))
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
