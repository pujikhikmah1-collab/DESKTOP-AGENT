use std::env;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const DEFAULT_NOISE_THRESHOLD: &str = "-32dB";
const DEFAULT_MIN_SILENCE: f64 = 1.2;
const DEFAULT_MIN_TRACK: f64 = 45.0;
static TEMP_FILE_SEQUENCE: AtomicU64 = AtomicU64::new(0);

struct Options {
    input: Option<PathBuf>,
    output: Option<PathBuf>,
    noise: String,
    min_silence: f64,
    min_track: f64,
    open_output: bool,
}

struct MediaInfo {
    duration: f64,
    has_video: bool,
}

struct SplitResult {
    output_dir: PathBuf,
    track_count: usize,
    playlist: PathBuf,
}

struct ProgressDialog {
    child: Child,
    stdin: Option<ChildStdin>,
    failed: bool,
}

impl ProgressDialog {
    fn new() -> Result<Self, String> {
        let mut child = Command::new("zenity")
            .args([
                "--progress",
                "--title=Flowork Audio Splitter",
                "--text=Preparing media...",
                "--percentage=0",
                "--auto-close",
                "--no-cancel",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|error| format!("Could not open progress window: {error}"))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "Could not connect to progress window.".to_owned())?;
        Ok(Self {
            child,
            stdin: Some(stdin),
            failed: false,
        })
    }

    fn update(&mut self, percent: u8, message: &str) {
        let Some(stdin) = self.stdin.as_mut() else {
            return;
        };
        if writeln!(stdin, "# {message}")
            .and_then(|_| writeln!(stdin, "{}", percent.min(100)))
            .and_then(|_| stdin.flush())
            .is_err()
        {
            self.failed = true;
            self.stdin = None;
        }
    }

    fn close(mut self) {
        self.update(100, "Complete");
        self.stdin = None;
        if self.failed {
            eprintln!("The progress window stopped receiving updates.");
        }
        if let Err(error) = self.child.wait() {
            eprintln!("Could not close progress window cleanly: {error}");
        }
    }
}

fn main() {
    let args: Vec<OsString> = env::args_os().skip(1).collect();
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!("{}", help_text());
        return;
    }
    if args.is_empty()
        || args
            .first()
            .is_some_and(|arg| arg == "--choose" || arg == "--gui")
    {
        std::process::exit(run_file_picker());
    }

    match parse_options(args) {
        Ok(options) => match run_split(&options, |percent, label| {
            println!("{percent:3}% {label}");
        }) {
            Ok(result) => {
                println!(
                    "Split {} track(s) to {} (playlist: {}).",
                    result.track_count,
                    result.output_dir.display(),
                    result.playlist.display()
                );
                if options.open_output {
                    open_output_folder(&result.output_dir);
                }
            }
            Err(error) => {
                eprintln!("Track splitting failed: {error}");
                std::process::exit(1);
            }
        },
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(2);
        }
    }
}

fn parse_options(args: Vec<OsString>) -> Result<Options, String> {
    let mut options = Options {
        input: None,
        output: None,
        noise: DEFAULT_NOISE_THRESHOLD.to_owned(),
        min_silence: DEFAULT_MIN_SILENCE,
        min_track: DEFAULT_MIN_TRACK,
        open_output: false,
    };
    let mut args = args.into_iter();
    while let Some(argument) = args.next() {
        let argument = argument.to_string_lossy();
        match argument.as_ref() {
            "--help" | "-h" => return Err(help_text().to_owned()),
            "-o" | "--output" => {
                options.output = Some(PathBuf::from(
                    args.next()
                        .ok_or_else(|| format!("{argument} requires a path."))?,
                ));
            }
            "--noise" => {
                options.noise = args
                    .next()
                    .ok_or_else(|| "--noise requires a dB threshold.".to_owned())?
                    .to_string_lossy()
                    .into_owned();
            }
            "--silence-len" => {
                options.min_silence = parse_positive_value(args.next(), "--silence-len")?;
            }
            "--min-track-len" => {
                options.min_track = parse_positive_value(args.next(), "--min-track-len")?;
            }
            "--open" => options.open_output = true,
            value if value.starts_with('-') => {
                return Err(format!("Unknown option: {value}\n\n{}", help_text()));
            }
            _ if options.input.is_none() => {
                options.input = Some(PathBuf::from(argument.as_ref()));
            }
            _ => return Err(format!("Unexpected argument: {argument}")),
        }
    }

    if options.input.is_none() {
        return Err(help_text().to_owned());
    }
    Ok(options)
}

fn parse_positive_value(value: Option<OsString>, option: &str) -> Result<f64, String> {
    let value = value.ok_or_else(|| format!("{option} requires a value."))?;
    let parsed = value
        .to_string_lossy()
        .parse::<f64>()
        .map_err(|error| format!("Invalid value for {option}: {error}"))?;
    if !parsed.is_finite() || parsed <= 0.0 {
        return Err(format!("{option} must be a positive number."));
    }
    Ok(parsed)
}

fn help_text() -> &'static str {
    "Flowork Rust Audio Splitter\n\
     Usage: flowork-track-split [FILE] [OPTIONS]\n\
     With no FILE, opens a chooser for audio or video media.\n\
     Options: -o, --output DIR  --noise DB  --silence-len SECONDS\n\
              --min-track-len SECONDS  --open  --choose"
}

fn run_file_picker() -> i32 {
    let selected = match choose_media_file() {
        Ok(Some(path)) => path,
        Ok(None) => return 0,
        Err(error) => {
            show_message("error", &error);
            return 1;
        }
    };

    let mut progress = match ProgressDialog::new() {
        Ok(progress) => progress,
        Err(error) => {
            show_message("error", &error);
            return 1;
        }
    };
    let options = Options {
        input: Some(selected),
        output: None,
        noise: DEFAULT_NOISE_THRESHOLD.to_owned(),
        min_silence: DEFAULT_MIN_SILENCE,
        min_track: DEFAULT_MIN_TRACK,
        open_output: false,
    };
    let result = run_split(&options, |percent, label| {
        progress.update(percent, label);
    });
    progress.close();

    match result {
        Ok(result) => {
            let message = format!(
                "Berhasil memisahkan {} lagu.\n\nFolder: {}",
                result.track_count,
                result.output_dir.display()
            );
            if ask_open_folder(&message) {
                open_output_folder(&result.output_dir);
            }
            0
        }
        Err(error) => {
            show_message("error", &format!("Gagal memisahkan media:\n\n{error}"));
            1
        }
    }
}

fn choose_media_file() -> Result<Option<PathBuf>, String> {
    let result = Command::new("zenity")
        .args([
            "--file-selection",
            "--title=Pilih file audio atau video untuk dipisah",
            "--file-filter=Audio dan video | *.aac *.aif *.aiff *.alac *.amr *.ape *.au *.caf *.flac *.m4a *.m4b *.mka *.mkv *.mp3 *.mp4 *.mpeg *.mpg *.mov *.ogg *.oga *.opus *.wav *.webm *.wma *.wmv",
            "--file-filter=Semua file | *",
        ])
        .output()
        .map_err(|error| format!("Could not open the media file picker: {error}"))?;
    if result.status.success() {
        let selected = String::from_utf8_lossy(&result.stdout).trim().to_owned();
        if selected.is_empty() {
            Ok(None)
        } else {
            Ok(Some(PathBuf::from(selected)))
        }
    } else if result.status.code() == Some(1) {
        Ok(None)
    } else {
        Err(format!(
            "The media file picker exited with status {}.",
            result.status
        ))
    }
}

fn run_split<F>(options: &Options, mut on_progress: F) -> Result<SplitResult, String>
where
    F: FnMut(u8, &str),
{
    let input = options
        .input
        .as_ref()
        .ok_or_else(|| "No input media file was selected.".to_owned())?;
    if !input.is_file() {
        return Err(format!("Input file does not exist: {}", input.display()));
    }
    if options.min_silence <= 0.0 || options.min_track <= 0.0 {
        return Err("Silence and track durations must be positive.".to_owned());
    }

    on_progress(3, "Checking media and audio stream");
    let media = probe_media(input)?;
    on_progress(10, "Scanning for song breaks");
    let gaps = detect_silence_gaps(input, &options.noise, options.min_silence)?;
    on_progress(35, "Preparing track boundaries");
    let intervals = calculate_track_intervals(media.duration, &gaps, options.min_track);
    let output_dir = match &options.output {
        Some(path) => {
            fs::create_dir_all(path)
                .map_err(|error| format!("Could not create {}: {error}", path.display()))?;
            path.clone()
        }
        None => create_unique_output_dir(input)?,
    };
    let base_name = clean_album_name(input);
    let extension = output_extension(input, media.has_video);
    let use_stream_copy = !media.has_video && supports_stream_copy(&extension);
    let playlist = output_dir.join(format!("{base_name}.m3u"));
    if playlist.exists() {
        return Err(format!(
            "Refusing to overwrite existing playlist: {}",
            playlist.display()
        ));
    }
    let mut playlist_entries = Vec::with_capacity(intervals.len());

    for (index, (start, end)) in intervals.iter().copied().enumerate() {
        let track_number = index + 1;
        let percent = 40 + (55 * track_number / intervals.len().max(1)) as u8;
        on_progress(
            percent,
            &format!("Splitting track {track_number}/{}", intervals.len()),
        );
        let filename = format!("Track_{track_number:02}_{base_name}.{extension}");
        let destination = output_dir.join(&filename);
        if destination.exists() {
            return Err(format!(
                "Refusing to overwrite existing track: {}",
                destination.display()
            ));
        }
        let temporary_destination = temporary_output_path(&destination)?;
        let duration = (end - start).max(0.0);
        if duration <= 0.0 {
            return Err(format!("Invalid track interval at track {track_number}."));
        }

        if let Err(copy_error) = split_interval(
            input,
            &temporary_destination,
            start,
            duration,
            use_stream_copy,
        ) {
            if temporary_destination.exists() {
                fs::remove_file(&temporary_destination)
                    .map_err(|error| format!("Could not remove partial track: {error}"))?;
            }
            if use_stream_copy {
                if let Err(encode_error) =
                    split_interval(input, &temporary_destination, start, duration, false)
                {
                    if temporary_destination.exists() {
                        fs::remove_file(&temporary_destination)
                            .map_err(|error| format!("Could not remove partial track: {error}"))?;
                    }
                    return Err(format!(
                        "Could not split track {track_number}. Stream copy failed: {copy_error}. Re-encoding failed: {encode_error}"
                    ));
                }
            } else {
                return Err(format!(
                    "Could not split track {track_number}: {copy_error}"
                ));
            }
        }
        if destination.exists() {
            let _ = fs::remove_file(&temporary_destination);
            return Err(format!(
                "Refusing to overwrite existing track: {}",
                destination.display()
            ));
        }
        if let Err(error) = fs::hard_link(&temporary_destination, &destination) {
            let cleanup = fs::remove_file(&temporary_destination);
            let cleanup_message = cleanup
                .err()
                .map(|cleanup_error| format!(" Temporary file cleanup failed: {cleanup_error}"))
                .unwrap_or_default();
            return Err(format!(
                "Could not finalize track {} without overwriting existing files: {error}",
                destination.display()
            ) + &cleanup_message);
        }
        fs::remove_file(&temporary_destination)
            .map_err(|error| format!("Could not clean temporary track file: {error}"))?;
        playlist_entries.push(filename);
    }

    write_playlist(&playlist, &base_name, &playlist_entries)?;
    on_progress(98, "Writing playlist");
    Ok(SplitResult {
        output_dir,
        track_count: intervals.len(),
        playlist,
    })
}

fn probe_media(input: &Path) -> Result<MediaInfo, String> {
    let output = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration:stream=codec_type",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
        ])
        .arg(input)
        .output()
        .map_err(|error| format!("Could not run ffprobe: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "ffprobe could not read this file: {}",
            trimmed_stderr(&output.stderr)
        ));
    }

    let text = String::from_utf8_lossy(&output.stdout);
    let mut duration = None;
    let mut has_audio = false;
    let mut has_video = false;
    for line in text.lines().map(str::trim) {
        match line {
            "audio" => has_audio = true,
            "video" => has_video = true,
            _ => {
                if let Ok(value) = line.parse::<f64>() {
                    if value.is_finite() && value > 0.0 {
                        duration = Some(value);
                    }
                }
            }
        }
    }
    if !has_audio {
        return Err("This file has no audio stream to split.".to_owned());
    }
    let duration = duration.ok_or_else(|| "Could not determine media duration.".to_owned())?;
    Ok(MediaInfo {
        duration,
        has_video,
    })
}

fn detect_silence_gaps(
    input: &Path,
    noise_threshold: &str,
    min_silence: f64,
) -> Result<Vec<(f64, f64)>, String> {
    let filter = format!("silencedetect=noise={noise_threshold}:d={min_silence}");
    let mut child = Command::new("ffmpeg")
        .args(["-hide_banner", "-nostats", "-i"])
        .arg(input)
        .args(["-map", "0:a:0", "-vn", "-af", &filter, "-f", "null", "-"])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("Could not run ffmpeg: {error}"))?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "Could not read ffmpeg silence detection output.".to_owned())?;
    let mut gaps = Vec::new();
    let mut current_start = None;
    for line in BufReader::new(stderr).lines() {
        let line = line.map_err(|error| format!("Could not read ffmpeg output: {error}"))?;
        if let Some(start) = parse_marker(&line, "silence_start:") {
            current_start = Some(start);
        }
        if let Some(end) = parse_marker(&line, "silence_end:") {
            if let Some(start) = current_start.take() {
                gaps.push((start, end));
            }
        }
    }
    let status = child
        .wait()
        .map_err(|error| format!("Could not wait for ffmpeg: {error}"))?;
    if !status.success() {
        return Err(format!(
            "ffmpeg could not scan this file: exit status {status}"
        ));
    }
    Ok(gaps)
}

fn parse_marker(line: &str, marker: &str) -> Option<f64> {
    let value = line.split_once(marker)?.1.trim_start();
    let numeric: String = value
        .chars()
        .take_while(|character| character.is_ascii_digit() || matches!(character, '.' | '-'))
        .collect();
    let parsed = numeric.parse::<f64>().ok()?;
    parsed.is_finite().then_some(parsed)
}

fn calculate_track_intervals(
    total_duration: f64,
    silence_gaps: &[(f64, f64)],
    min_track_duration: f64,
) -> Vec<(f64, f64)> {
    if !total_duration.is_finite() || total_duration <= 0.0 {
        return Vec::new();
    }
    let cut_points: Vec<f64> = silence_gaps
        .iter()
        .filter_map(|(start, end)| {
            if !start.is_finite()
                || !end.is_finite()
                || end <= start
                || *end < 5.0
                || *start > total_duration - 5.0
            {
                return None;
            }
            let midpoint = ((start + end) * 0.5).clamp(0.0, total_duration);
            Some(midpoint)
        })
        .collect();
    if cut_points.is_empty() {
        return vec![(0.0, total_duration)];
    }

    let mut intervals = Vec::with_capacity(cut_points.len() + 1);
    let mut previous = 0.0;
    for point in cut_points {
        if point > previous {
            intervals.push((previous, point));
            previous = point;
        }
    }
    if previous < total_duration {
        intervals.push((previous, total_duration));
    }
    if intervals.is_empty() {
        return vec![(0.0, total_duration)];
    }

    let mut guarded = Vec::with_capacity(intervals.len());
    for (start, end) in intervals {
        if end - start < min_track_duration && !guarded.is_empty() {
            let (previous_start, _) = guarded.pop().expect("checked non-empty");
            guarded.push((previous_start, end));
        } else {
            guarded.push((start, end));
        }
    }
    if guarded.len() > 1 {
        let (last_start, last_end) = *guarded.last().expect("checked non-empty");
        if last_end - last_start < min_track_duration {
            guarded.pop();
            let (previous_start, _) = guarded.pop().expect("more than one interval");
            guarded.push((previous_start, last_end));
        }
    }
    guarded
}

fn output_extension(input: &Path, has_video: bool) -> String {
    if has_video {
        return "mp3".to_owned();
    }
    let extension = input
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if supports_stream_copy(&extension) {
        extension
    } else {
        "mp3".to_owned()
    }
}

fn supports_stream_copy(extension: &str) -> bool {
    matches!(
        extension,
        "aac"
            | "aif"
            | "aiff"
            | "alac"
            | "ac3"
            | "au"
            | "caf"
            | "flac"
            | "m4a"
            | "m4b"
            | "mka"
            | "mp3"
            | "oga"
            | "ogg"
            | "opus"
            | "wav"
    )
}

fn split_interval(
    input: &Path,
    destination: &Path,
    start: f64,
    duration: f64,
    stream_copy: bool,
) -> Result<(), String> {
    let mut command = Command::new("ffmpeg");
    command
        .args(["-hide_banner", "-loglevel", "error", "-n", "-ss"])
        .arg(format!("{start:.3}"))
        .arg("-i")
        .arg(input)
        .arg("-t")
        .arg(format!("{duration:.3}"))
        .args(["-map", "0:a:0", "-vn"]);
    if stream_copy {
        command.args(["-c:a", "copy", "-avoid_negative_ts", "make_zero"]);
    } else if destination.extension().is_some_and(|ext| ext == "mp3") {
        command.args(["-c:a", "libmp3lame", "-q:a", "2"]);
    }
    let output = command
        .arg(destination)
        .output()
        .map_err(|error| format!("Could not start ffmpeg: {error}"))?;
    if !output.status.success() {
        return Err(trimmed_stderr(&output.stderr));
    }
    if !destination.is_file() {
        return Err("ffmpeg reported success but did not create an output track.".to_owned());
    }
    let metadata = fs::metadata(destination)
        .map_err(|error| format!("Could not inspect output track: {error}"))?;
    if metadata.len() == 0 {
        return Err("ffmpeg created an empty output track.".to_owned());
    }
    Ok(())
}

fn temporary_output_path(destination: &Path) -> Result<PathBuf, String> {
    let parent = destination
        .parent()
        .ok_or_else(|| "Output track has no parent directory.".to_owned())?;
    let stem = destination
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("track");
    let extension = destination
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("mp3");
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| format!("System clock is invalid: {error}"))?
        .as_nanos();
    let sequence = TEMP_FILE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    Ok(parent.join(format!(
        ".{stem}.{}.{}.{}.tmp.{extension}",
        std::process::id(),
        timestamp,
        sequence
    )))
}

fn create_unique_output_dir(input: &Path) -> Result<PathBuf, String> {
    let music_dir = music_directory()?;
    let parent = music_dir.join("Splits");
    fs::create_dir_all(&parent)
        .map_err(|error| format!("Could not create {}: {error}", parent.display()))?;
    let base_name = clean_album_name(input);
    for suffix in 1..=999_u32 {
        let folder_name = if suffix == 1 {
            base_name.clone()
        } else {
            format!("{base_name} ({suffix})")
        };
        let candidate = parent.join(folder_name);
        match fs::create_dir(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => {
                return Err(format!("Could not create {}: {error}", candidate.display()));
            }
        }
    }
    Err("Could not find an unused output folder name.".to_owned())
}

fn music_directory() -> Result<PathBuf, String> {
    let home = env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "HOME is not set; cannot find the Music folder.".to_owned())?;
    let config_file = home.join(".config/user-dirs.dirs");
    if let Ok(contents) = fs::read_to_string(config_file) {
        for line in contents.lines().map(str::trim) {
            if let Some(value) = line.strip_prefix("XDG_MUSIC_DIR=") {
                let value = value.trim().trim_matches('"');
                let resolved = value
                    .replace("${HOME}", &home.to_string_lossy())
                    .replace("$HOME", &home.to_string_lossy());
                let path = PathBuf::from(resolved);
                if path.is_absolute() {
                    return Ok(path);
                }
            }
        }
    }
    Ok(home.join("Music"))
}

fn clean_album_name(input: &Path) -> String {
    let stem = input
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("Playlist");
    let mut result = String::new();
    let mut separator = false;
    for character in stem.chars() {
        if character.is_alphanumeric() || character == '-' || character == '_' {
            if separator && !result.is_empty() {
                result.push('_');
            }
            result.push(character);
            separator = false;
        } else {
            separator = true;
        }
    }
    let name = result.trim_matches('_');
    if name.is_empty() {
        "Playlist_Split".to_owned()
    } else {
        name.to_owned()
    }
}

fn write_playlist(path: &Path, name: &str, tracks: &[String]) -> Result<(), String> {
    let file = File::create(path)
        .map_err(|error| format!("Could not create playlist {}: {error}", path.display()))?;
    let mut writer = BufWriter::new(file);
    writeln!(writer, "#EXTM3U").map_err(|error| format!("Could not write playlist: {error}"))?;
    writeln!(writer, "#PLAYLIST:{name}")
        .map_err(|error| format!("Could not write playlist: {error}"))?;
    for track in tracks {
        writeln!(writer, "{track}")
            .map_err(|error| format!("Could not write playlist: {error}"))?;
    }
    writer
        .flush()
        .map_err(|error| format!("Could not finish playlist: {error}"))
}

fn trimmed_stderr(stderr: &[u8]) -> String {
    let message = String::from_utf8_lossy(stderr);
    let message = message.trim();
    if message.is_empty() {
        "No diagnostic message was provided.".to_owned()
    } else {
        message
            .chars()
            .rev()
            .take(1200)
            .collect::<String>()
            .chars()
            .rev()
            .collect()
    }
}

fn show_message(kind: &str, message: &str) {
    let option = if kind == "error" { "--error" } else { "--info" };
    if let Err(error) = Command::new("zenity")
        .args([option, "--title=Flowork Audio Splitter", "--text"])
        .arg(message)
        .status()
    {
        eprintln!("Could not show a message dialog: {error}. {message}");
    }
}

fn ask_open_folder(message: &str) -> bool {
    Command::new("zenity")
        .args([
            "--question",
            "--title=Flowork Audio Splitter",
            "--ok-label=Buka Folder",
            "--cancel-label=Nanti",
            "--text",
        ])
        .arg(message)
        .status()
        .is_ok_and(|status| status.success())
}

fn open_output_folder(path: &Path) {
    if let Err(error) = Command::new("xdg-open").arg(path).spawn() {
        eprintln!("Could not open output folder {}: {error}", path.display());
    }
}

#[cfg(test)]
mod tests {
    use super::{calculate_track_intervals, clean_album_name, parse_marker, supports_stream_copy};
    use std::path::Path;

    #[test]
    fn parses_ffmpeg_silence_markers() {
        assert_eq!(
            parse_marker(
                "[silencedetect @ 0x1] silence_start: 12.375",
                "silence_start:"
            ),
            Some(12.375)
        );
        assert_eq!(
            parse_marker(
                "[silencedetect @ 0x1] silence_end: -0.125 | silence_duration: 0.5",
                "silence_end:"
            ),
            Some(-0.125)
        );
        assert_eq!(
            parse_marker("no silence in this frame", "silence_end:"),
            None
        );
    }

    #[test]
    fn splits_at_long_silence_and_merges_short_tail() {
        let intervals =
            calculate_track_intervals(200.0, &[(59.0, 61.0), (119.0, 121.0), (178.0, 180.0)], 45.0);
        assert_eq!(intervals, vec![(0.0, 60.0), (60.0, 120.0), (120.0, 200.0)]);
    }

    #[test]
    fn ignores_leading_and_trailing_silence() {
        let intervals =
            calculate_track_intervals(120.0, &[(0.0, 3.0), (58.0, 62.0), (116.0, 120.0)], 30.0);
        assert_eq!(intervals, vec![(0.0, 60.0), (60.0, 120.0)]);
    }

    #[test]
    fn routes_video_and_unknown_audio_to_mp3() {
        assert_eq!(
            super::output_extension(Path::new("playlist.mp4"), true),
            "mp3"
        );
        assert_eq!(
            super::output_extension(Path::new("playlist.xyz"), false),
            "mp3"
        );
        assert_eq!(
            super::output_extension(Path::new("playlist.flac"), false),
            "flac"
        );
        assert!(!supports_stream_copy("xyz"));
    }

    #[test]
    fn sanitizes_album_names_for_output_paths() {
        assert_eq!(
            clean_album_name(Path::new("Long Playlist (Live).mp4")),
            "Long_Playlist_Live"
        );
        assert_eq!(clean_album_name(Path::new("..mp3")), "Playlist_Split");
    }
}
