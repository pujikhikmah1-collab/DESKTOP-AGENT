#!/usr/bin/env python3
# FLOWORKOS.COM
# Contributor: floworkos@gmail.com
"""Build a randomized 15-track 4K music compilation with chapters and a cover tracklist."""

from dataclasses import dataclass
from datetime import datetime
import argparse
import json
import math
import os
import random
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

TRACK_COUNT = 15
AUDIO_SUFFIXES = {".aac", ".flac", ".m4a", ".mp3", ".ogg", ".opus", ".wav"}
IMAGE_FILTER = "Cover image | *.png *.jpg *.jpeg *.webp *.bmp *.tif *.tiff"
FONT = "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"
ZENITY = "/usr/bin/zenity"
ALACRITTY = "/usr/bin/alacritty"
CONVERT = "/usr/bin/convert"
FFMPEG = "/usr/bin/ffmpeg"
FFPROBE = "/usr/bin/ffprobe"
RENDERER = "/opt/floworkos/bin/flowork-render-4k"


@dataclass(frozen=True)
class Track:
    path: Path
    title: str
    duration: float
    start: float
    end: float


def normalize_title(filename: str) -> str:
    stem = Path(filename).stem
    cleaned = "".join(character.upper() if character.isalnum() else " " for character in stem)
    return " ".join(cleaned.split())


def format_timestamp(seconds: float) -> str:
    total = max(0, int(seconds + 0.5))
    hours, remainder = divmod(total, 3600)
    minutes, seconds = divmod(remainder, 60)
    if hours:
        return f"{hours:02d}:{minutes:02d}:{seconds:02d}"
    return f"{minutes:02d}:{seconds:02d}"


def make_track_ranges(items: list[tuple[Path, float]]) -> list[Track]:
    tracks = []
    cursor = 0.0
    for path, duration in items:
        if not math.isfinite(duration) or duration <= 0:
            raise ValueError(f"Invalid audio duration for {path}: {duration}")
        title = normalize_title(path.name)
        if not title:
            raise ValueError(f"Audio filename has no letters or numbers: {path.name}")
        end = cursor + duration
        tracks.append(Track(path=path, title=title, duration=duration, start=cursor, end=end))
        cursor = end
    return tracks


def scan_audio_files(folder: Path) -> list[Path]:
    root = folder.expanduser().resolve()
    if not root.is_dir():
        raise ValueError(f"Music folder is not a directory: {root}")
    files = []
    for path in root.rglob("*"):
        if path.is_symlink() or not path.is_file():
            continue
        relative = path.relative_to(root)
        if any(part.startswith(".") for part in relative.parts):
            continue
        if path.suffix.casefold() in AUDIO_SUFFIXES and normalize_title(path.name):
            files.append(path)
    return sorted(files, key=lambda path: str(path).casefold())


def select_random_tracks(files: list[Path], rng: random.Random | None = None) -> list[Path]:
    if len(files) < TRACK_COUNT:
        raise ValueError(f"At least {TRACK_COUNT} audio files are required.")
    return (rng or random.SystemRandom()).sample(files, TRACK_COUNT)


def build_concat_filter(track_count: int) -> str:
    if track_count < 1:
        raise ValueError("At least one audio track is required.")
    filters = []
    for index in range(track_count):
        filters.append(
            f"[{index}:a:0]aresample=48000,"
            f"aformat=sample_fmts=fltp:channel_layouts=stereo,"
            f"asetpts=PTS-STARTPTS[a{index}]"
        )
    inputs = "".join(f"[a{index}]" for index in range(track_count))
    filters.append(f"{inputs}concat=n={track_count}:v=0:a=1[aout]")
    return ";".join(filters)


def probe_audio_duration(path: Path) -> float:
    result = subprocess.run(
        [
            FFPROBE,
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
            str(path),
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    if result.returncode:
        detail = result.stderr.strip() or f"ffprobe exited with {result.returncode}"
        raise RuntimeError(f"Cannot read audio duration for {path}: {detail}")
    try:
        duration = float(result.stdout.strip())
    except ValueError as error:
        raise RuntimeError(f"ffprobe returned an invalid duration for {path}") from error
    if not math.isfinite(duration) or duration <= 0:
        raise RuntimeError(f"Audio duration is not positive for {path}")
    return duration


def measure_tracks(paths: list[Path]) -> list[Track]:
    return make_track_ranges([(path, probe_audio_duration(path)) for path in paths])


def track_range(track: Track) -> str:
    return f"{format_timestamp(track.start)} - {format_timestamp(track.end)}"


def tracklist_text(tracks: list[Track]) -> str:
    lines = ["FLOWORK MUSIC COMPILATION", ""]
    lines.extend(
        f"{index:02d}. {track_range(track)}  {track.title}"
        for index, track in enumerate(tracks, start=1)
    )
    return "\n".join(lines) + "\n"


def write_ffmetadata(path: Path, tracks: list[Track]) -> None:
    lines = [
        ";FFMETADATA1",
        "title=FLOWORK MUSIC COMPILATION",
        "",
    ]
    for track in tracks:
        start_ms = max(0, round(track.start * 1000))
        end_ms = max(start_ms + 1, round(track.end * 1000))
        lines.extend(
            [
                "[CHAPTER]",
                "TIMEBASE=1/1000",
                f"START={start_ms}",
                f"END={end_ms}",
                f"title={track.title}",
                "",
            ]
        )
    path.write_text("\n".join(lines), encoding="utf-8")


def run_checked(command: list[str], stage: str) -> None:
    print(f"\n[{stage}]")
    try:
        result = subprocess.run(command, check=False)
    except OSError as error:
        raise RuntimeError(f"Unable to start {stage}: {error}") from error
    if result.returncode:
        raise RuntimeError(f"{stage} failed with exit code {result.returncode}")


def create_tracklist_cover(source: Path, tracks: list[Track], output: Path) -> None:
    command = [
        CONVERT,
        "(",
        str(source),
        "-auto-orient",
        "-resize",
        "3840x2160^",
        "-gravity",
        "center",
        "-extent",
        "3840x2160",
        "-blur",
        "0x38",
        "-brightness-contrast",
        "-20x0",
        ")",
        "(",
        str(source),
        "-auto-orient",
        "-resize",
        "1500x1500",
        "-background",
        "none",
        "-gravity",
        "center",
        "-extent",
        "1500x1500",
        ")",
        "-gravity",
        "West",
        "-geometry",
        "+110+0",
        "-composite",
        "-fill",
        "none",
        "-stroke",
        "rgba(255,255,255,0.75)",
        "-strokewidth",
        "5",
        "-draw",
        "rectangle 110,330 1610,1830",
        "-fill",
        "rgba(2,8,18,0.84)",
        "-draw",
        "roundrectangle 1780,80 3790,2080 36,36",
        "-font",
        FONT,
        "-gravity",
        "NorthWest",
        "-fill",
        "#00e5ff",
        "-pointsize",
        "54",
        "-annotate",
        "+1850+205",
        "FLOWORK MUSIC COMPILATION",
        "-fill",
        "#a9c5d4",
        "-pointsize",
        "28",
        "-annotate",
        "+1850+260",
        "15 RANDOM TRACKS  |  4K UHD",
    ]
    for index, track in enumerate(tracks, start=1):
        y = 335 + (index - 1) * 108
        label = f"{index:02d}. {track.title}"
        font_size = max(18, min(40, int(1760 / max(1, len(label) * 0.64))))
        command.extend(
            [
                "-fill",
                "#ffffff",
                "-pointsize",
                str(font_size),
                "-annotate",
                f"+1850+{y}",
                label,
                "-fill",
                "#00e5ff",
                "-pointsize",
                "25",
                "-annotate",
                f"+1850+{y + 40}",
                track_range(track),
            ]
        )
    command.append(str(output))
    run_checked(command, "Creating the 4K tracklist cover")


def combine_audio(tracks: list[Track], output: Path) -> None:
    command = [FFMPEG, "-hide_banner", "-loglevel", "warning", "-nostdin", "-y"]
    for track in tracks:
        command.extend(["-i", str(track.path)])
    command.extend(
        [
            "-filter_complex",
            build_concat_filter(len(tracks)),
            "-map",
            "[aout]",
            "-map_metadata",
            "-1",
            "-c:a",
            "flac",
            "-compression_level",
            "8",
            "-metadata",
            "title=FLOWORK MUSIC COMPILATION",
            str(output),
        ]
    )
    run_checked(command, "Joining the selected songs without gaps")


def create_silent_renderer_audio(duration: float, output: Path) -> None:
    run_checked(
        [
            FFMPEG,
            "-hide_banner",
            "-loglevel",
            "warning",
            "-nostdin",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "anullsrc=channel_layout=stereo:sample_rate=48000",
            "-t",
            f"{duration:.6f}",
            "-c:a",
            "flac",
            str(output),
        ],
        "Preparing the static renderer audio feed",
    )


def verify_video(path: Path, expected_chapters: int) -> tuple[float, int, int]:
    result = subprocess.run(
        [
            FFPROBE,
            "-v",
            "error",
            "-show_entries",
            "stream=codec_type,width,height:format=duration",
            "-show_chapters",
            "-of",
            "json",
            str(path),
        ],
        capture_output=True,
        text=True,
        check=False,
    )
    if result.returncode:
        raise RuntimeError(result.stderr.strip() or "Unable to verify rendered MP4.")
    try:
        metadata = json.loads(result.stdout)
        video = next(stream for stream in metadata["streams"] if stream["codec_type"] == "video")
        audio = next(stream for stream in metadata["streams"] if stream["codec_type"] == "audio")
        duration = float(metadata["format"]["duration"])
    except (KeyError, StopIteration, ValueError, json.JSONDecodeError) as error:
        raise RuntimeError("The rendered MP4 is missing required video/audio metadata.") from error
    if (video.get("width"), video.get("height")) != (3840, 2160):
        raise RuntimeError(
            f"Expected 3840x2160 output, got {video.get('width')}x{video.get('height')}."
        )
    if len(metadata.get("chapters", [])) != expected_chapters:
        raise RuntimeError(
            f"Expected {expected_chapters} embedded chapters, "
            f"got {len(metadata.get('chapters', []))}."
        )
    if not math.isfinite(duration) or duration <= 0 or not audio:
        raise RuntimeError("Rendered MP4 has no valid audio duration.")
    return duration, video["width"], video["height"]


def ensure_outputs_available(output: Path, overwrite_confirmed: bool) -> Path:
    tracklist_path = output.with_suffix(".txt")
    existing = [path for path in (output, tracklist_path) if path.exists()]
    if existing and not overwrite_confirmed:
        raise ValueError(
            "Output already exists; confirm replacement in the Menu 8 wizard: "
            + ", ".join(str(path) for path in existing)
        )
    return tracklist_path


def render_compilation(
    cover: Path,
    output: Path,
    songs: list[Path],
    overwrite_confirmed: bool = False,
) -> Path:
    ensure_render_tools()
    if len(songs) != TRACK_COUNT:
        raise ValueError(f"Exactly {TRACK_COUNT} songs are required; got {len(songs)}.")
    cover = cover.expanduser().resolve()
    output = output.expanduser().resolve()
    tracklist_path = ensure_outputs_available(output, overwrite_confirmed)
    if not cover.is_file():
        raise ValueError(f"Cover image does not exist: {cover}")
    missing = [path for path in songs if not path.is_file()]
    if missing:
        raise ValueError(f"Song file is missing: {missing[0]}")
    if output.suffix.casefold() != ".mp4":
        raise ValueError("The output filename must end in .mp4.")
    output.parent.mkdir(parents=True, exist_ok=True)

    tracks = measure_tracks(songs)
    total = format_timestamp(tracks[-1].end)
    print(f"Preparing {len(tracks)} tracks; total duration: {total}")
    for index, track in enumerate(tracks, start=1):
        print(f"{index:02d}. {track_range(track)}  {track.title}")

    with tempfile.TemporaryDirectory(prefix="flowork_music_compilation_") as temporary:
        work = Path(temporary)
        cover_4k = work / "cover_tracklist.png"
        audio_flac = work / "compilation.flac"
        renderer_audio = work / "renderer_silence.flac"
        rendered = work / "rendered.mp4"
        metadata = work / "chapters.ffmeta"
        final_staged = work / "final.mp4"

        create_tracklist_cover(cover, tracks, cover_4k)
        combine_audio(tracks, audio_flac)
        # Node 07's compiled "none" visualizer path currently leaves an audio split unused.
        create_silent_renderer_audio(tracks[-1].end, renderer_audio)
        run_checked(
            [
                RENDERER,
                "--audio",
                str(renderer_audio),
                "--image",
                str(cover_4k),
                "--output",
                str(rendered),
                "--motion",
                "still",
                "--fit",
                "smart_blur",
                "--visualizer",
                "subtle_pulse",
                "--mastering",
                "original",
                "--encoder",
                "auto",
            ],
            "Rendering the static-cover 4K video",
        )
        write_ffmetadata(metadata, tracks)
        run_checked(
            [
                FFMPEG,
                "-hide_banner",
                "-loglevel",
                "warning",
                "-nostdin",
                "-y",
                "-i",
                str(rendered),
                "-i",
                str(audio_flac),
                "-f",
                "ffmetadata",
                "-i",
                str(metadata),
                "-map",
                "0:v:0",
                "-map",
                "1:a:0",
                "-map_metadata",
                "2",
                "-map_chapters",
                "2",
                "-c:v",
                "copy",
                "-c:a",
                "aac",
                "-b:a",
                "256k",
                "-shortest",
                str(final_staged),
            ],
            "Embedding chapter markers in the 4K MP4",
        )
        duration, width, height = verify_video(final_staged, len(tracks))
        with tempfile.NamedTemporaryFile(
            prefix=f".{output.stem}.flowork-",
            suffix=".mp4",
            dir=output.parent,
            delete=False,
        ) as staged_file:
            staged_output = Path(staged_file.name)
        try:
            shutil.copyfile(final_staged, staged_output)
            os.replace(staged_output, output)
        finally:
            staged_output.unlink(missing_ok=True)

    tracklist_path.write_text(tracklist_text(tracks), encoding="utf-8")
    print(f"\nVerified: {width}x{height}, {len(tracks)} chapters, {format_timestamp(duration)}")
    print(f"Video: {output}")
    print(f"Tracklist: {tracklist_path}")
    return output


def dialog(kind: str, *options: str) -> subprocess.CompletedProcess[str]:
    title = next(
        (option for option in options if option.startswith("--title=")),
        "--title=Flowork Music Compilation",
    )
    remaining = [option for option in options if not option.startswith("--title=")]
    return subprocess.run(
        [ZENITY, f"--{kind}", title, *remaining],
        capture_output=True,
        text=True,
        check=False,
    )


def choose_file(title: str, *options: str) -> str | None:
    result = dialog("file-selection", f"--title={title}", *options)
    if result.returncode == 1:
        return None
    if result.returncode:
        raise RuntimeError(result.stderr.strip() or f"File picker exited with {result.returncode}")
    return result.stdout.rstrip("\n")


def show_error(message: str) -> None:
    if not Path(ZENITY).is_file():
        print(message, file=sys.stderr)
        return
    result = dialog("error", f"--text={message}", "--width=560")
    if result.returncode:
        print(message, file=sys.stderr)


def ensure_tools() -> None:
    ensure_render_tools()
    missing = [tool for tool in (ZENITY, ALACRITTY) if not Path(tool).is_file()]
    if missing:
        raise RuntimeError("Required media tools are missing: " + ", ".join(missing))


def ensure_render_tools() -> None:
    missing = [
        tool
        for tool in (CONVERT, FONT, FFMPEG, FFPROBE, RENDERER)
        if not Path(tool).is_file()
    ]
    if missing:
        raise RuntimeError("Required render tools are missing: " + ", ".join(missing))


def preview_tracks(tracks: list[Track]) -> str:
    lines = [
        f"{index:02d}. {track.title}  |  {track_range(track)}"
        for index, track in enumerate(tracks, start=1)
    ]
    return "Selected 15 songs in randomized order:\n\n" + "\n".join(lines)


def choose_tracks(files: list[Path]) -> list[Track] | None:
    while True:
        paths = select_random_tracks(files)
        tracks = measure_tracks(paths)
        result = dialog(
            "question",
            f"--text={preview_tracks(tracks)}",
            "--width=760",
            "--height=700",
            "--ok-label=Use this selection",
            "--extra-button=Shuffle again",
        )
        if result.returncode == 1:
            return None
        if result.returncode:
            raise RuntimeError(
                result.stderr.strip() or f"Song selection dialog exited with {result.returncode}"
            )
        if result.stdout.strip() == "Shuffle again":
            continue
        return tracks


def run_wizard() -> int:
    ensure_tools()
    folder_name = dialog(
        "file-selection",
        "--title=Choose the folder containing your songs",
        "--directory",
    )
    if folder_name.returncode == 1:
        return 0
    if folder_name.returncode:
        raise RuntimeError(folder_name.stderr.strip() or "Unable to choose the music folder.")

    files = scan_audio_files(Path(folder_name.stdout.rstrip("\n")))
    if len(files) < TRACK_COUNT:
        raise ValueError(
            f"Found {len(files)} supported songs. Choose a folder with at least {TRACK_COUNT}."
        )
    print(f"Found {len(files)} supported audio files.")
    tracks = choose_tracks(files)
    if tracks is None:
        return 0

    cover_name = choose_file(
        "Choose the compilation cover",
        f"--file-filter={IMAGE_FILTER}",
        "--file-filter=All files | *",
    )
    if cover_name is None:
        return 0

    output_dir = Path.home() / "Videos" / "Flowork Music Compilations"
    output_dir.mkdir(parents=True, exist_ok=True)
    default_output = output_dir / f"FLOWORK_MIX_{datetime.now():%Y%m%d_%H%M%S}.mp4"
    output_name = choose_file(
        "Choose the final 4K MP4 location",
        "--save",
        f"--filename={default_output}",
        "--file-filter=MP4 video | *.mp4",
    )
    if output_name is None:
        return 0
    output = Path(output_name).expanduser()
    if output.suffix.casefold() != ".mp4":
        output = Path(f"{output}.mp4")
    existing = [path for path in (output, output.with_suffix(".txt")) if path.exists()]
    overwrite_confirmed = False
    if existing:
        result = dialog(
            "question",
            f"--text=These output files already exist and will be replaced:\n"
            f"{output}\n{tracklist_path}\nContinue?",
            "--ok-label=Replace outputs",
            "--cancel-label=Cancel",
        )
        if result.returncode != 0:
            return 0 if result.returncode == 1 else 1
        overwrite_confirmed = True

    command = [
        ALACRITTY,
        "--title",
        "Flowork Music Compilation",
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
        raise RuntimeError(f"Unable to open the render terminal: {error}") from error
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
            render_compilation(args.cover, args.output, args.song, args.overwrite_confirmed)
            return 0
        if args.cover or args.output or args.song:
            parser.error("--cover, --output, and --song are only used with --render.")
        return run_wizard()
    except (OSError, RuntimeError, ValueError) as error:
        if args.render:
            print(f"ERROR: {error}", file=sys.stderr)
            return 1
        show_error(str(error))
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
