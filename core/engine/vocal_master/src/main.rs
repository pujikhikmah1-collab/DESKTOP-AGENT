// FloworkOS.com Rust vocal and bass mastering engine.
use serde_json::Value;
use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

const TARGET_LUFS: f64 = -14.0;
const TARGET_TRUE_PEAK: f64 = -1.3;
const TARGET_LRA: f64 = 7.0;
const SAMPLE_RATE: u32 = 48_000;
const DSP_CHAIN: &str = concat!(
    "afftdn=nf=-58:nr=8:tn=1,",
    "highpass=f=35:poles=2,",
    "lowshelf=f=250:g=-1.0:t=q:w=0.707,",
    "equalizer=f=200:t=q:w=1.5:g=-1.2,",
    "equalizer=f=500:t=q:w=1.2:g=-0.8,",
    "acompressor=threshold=-14dB:ratio=3:attack=10:release=120:makeup=3dB:knee=6,",
    "lowshelf=f=90:g=12.5:t=q:w=0.707,",
    "equalizer=f=2800:t=q:w=1.2:g=11.5,",
    "highshelf=f=8000:g=2.0:t=q:w=0.707,",
    "deesser=i=0.35:m=0.5:f=0.55:s=o,",
    "alimiter=limit=-1.3dB:attack=5:release=250:level=disabled"
);
static TEMP_FILE_SEQUENCE: AtomicU64 = AtomicU64::new(0);

struct Options {
    inputs: Vec<PathBuf>,
    output_dir: Option<PathBuf>,
    open_output: bool,
}

struct LoudnessStats {
    input_i: f64,
    input_tp: f64,
    input_lra: f64,
    input_thresh: f64,
    target_offset: f64,
}

struct BatchResult {
    output_dir: PathBuf,
    outputs: Vec<PathBuf>,
    errors: Vec<String>,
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
                "--title=Flowork Audio Mastering",
                "--text=Preparing batch...",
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

    fn update(&mut self, percent: usize, message: &str) {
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
        Ok(options) => match run_batch(&options, |percent, label| {
            println!("{percent:3}% {label}");
        }) {
            Ok(result) => {
                for output in &result.outputs {
                    println!("Created {}", output.display());
                }
                for error in &result.errors {
                    eprintln!("{error}");
                }
                println!(
                    "Mastered {} of {} file(s) in {}.",
                    result.outputs.len(),
                    options.inputs.len(),
                    result.output_dir.display()
                );
                if options.open_output {
                    if let Err(error) = open_output_folder(&result.output_dir) {
                        eprintln!("{error}");
                    }
                }
                if !result.errors.is_empty() {
                    std::process::exit(1);
                }
            }
            Err(error) => {
                eprintln!("Audio mastering failed: {error}");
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
        inputs: Vec::new(),
        output_dir: None,
        open_output: false,
    };
    let mut args = args.into_iter();
    while let Some(argument) = args.next() {
        let argument = argument.to_string_lossy();
        if argument == "--" {
            options.inputs.extend(args.map(PathBuf::from));
            break;
        }
        match argument.as_ref() {
            "-o" | "--output-dir" => {
                options.output_dir = Some(PathBuf::from(
                    args.next()
                        .ok_or_else(|| format!("{argument} requires a path."))?,
                ));
            }
            "--open" => options.open_output = true,
            value if value.starts_with('-') => {
                return Err(format!("Unknown option: {value}\n\n{}", help_text()));
            }
            _ => options.inputs.push(PathBuf::from(argument.as_ref())),
        }
    }
    if options.inputs.is_empty() {
        return Err(help_text().to_owned());
    }
    Ok(options)
}

fn help_text() -> &'static str {
    "Flowork Rust Vocal Master\n\
     Usage: flowork-audio-mastering-rs [FILE ...] [OPTIONS]\n\
     With no FILE, opens a multi-file audio chooser.\n\
     Options: -o, --output-dir DIR  --open  --choose"
}

fn run_file_picker() -> i32 {
    let inputs = match choose_audio_files() {
        Ok(Some(paths)) => paths,
        Ok(None) => return 0,
        Err(error) => {
            show_message("error", &error);
            return 1;
        }
    };
    if inputs.is_empty() {
        return 0;
    }

    let options = Options {
        inputs,
        output_dir: None,
        open_output: true,
    };
    let mut progress = match ProgressDialog::new() {
        Ok(progress) => progress,
        Err(error) => {
            show_message("error", &error);
            return 1;
        }
    };
    let result = run_batch(&options, |percent, label| {
        progress.update(percent, label);
    });
    progress.close();

    match result {
        Ok(result) => {
            let mut message = format!(
                "Mastered {} of {} file(s).\nOutput: {}",
                result.outputs.len(),
                options.inputs.len(),
                result.output_dir.display()
            );
            if !result.errors.is_empty() {
                message.push_str("\n\nFiles that could not be processed:\n");
                message.push_str(&result.errors.join("\n"));
            }
            let kind = if result.errors.is_empty() {
                "info"
            } else {
                "warning"
            };
            show_message(kind, &message);
            if !result.outputs.is_empty() {
                if let Err(error) = open_output_folder(&result.output_dir) {
                    eprintln!("{error}");
                }
            }
            usize::from(!result.errors.is_empty()) as i32
        }
        Err(error) => {
            show_message("error", &error);
            1
        }
    }
}

fn choose_audio_files() -> Result<Option<Vec<PathBuf>>, String> {
    let separator = "--separator=\n";
    let output = Command::new("zenity")
        .args([
            "--file-selection",
            "--multiple",
            "--title=Select audio files to master",
            "--file-filter=Audio files | *.aac *.aif *.aiff *.alac *.ape *.au *.caf *.flac *.m4a *.m4b *.mp3 *.oga *.ogg *.opus *.wav *.wma",
            "--file-filter=All files | *",
            separator,
        ])
        .output()
        .map_err(|error| format!("Could not open audio file chooser: {error}"))?;
    if !output.status.success() {
        if output.status.code() == Some(1) && output.stderr.is_empty() {
            return Ok(None);
        }
        return Err(format!(
            "Audio file chooser failed: {}",
            trimmed_stderr(&output.stderr)
        ));
    }
    let selected: Vec<PathBuf> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|line| !line.is_empty())
        .map(PathBuf::from)
        .collect();
    Ok(Some(selected))
}

fn run_batch<F>(options: &Options, mut on_progress: F) -> Result<BatchResult, String>
where
    F: FnMut(usize, &str),
{
    if options.inputs.is_empty() {
        return Err("Select at least one audio file.".to_owned());
    }
    let output_dir = match &options.output_dir {
        Some(path) => {
            fs::create_dir_all(path)
                .map_err(|error| format!("Could not create {}: {error}", path.display()))?;
            path.clone()
        }
        None => create_batch_output_dir()?,
    };
    let total = options.inputs.len();
    let mut outputs = Vec::new();
    let mut errors = Vec::new();

    for (index, input) in options.inputs.iter().enumerate() {
        let filename = input
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("audio file");
        let file_start = 5 + index * 90 / total;
        let file_end = 5 + (index + 1) * 90 / total;
        on_progress(
            file_start,
            &format!("Checking {}/{}: {filename}", index + 1, total),
        );

        match master_one(input, &output_dir, |phase, fraction| {
            let phase_start = if phase == "Rendering WAV" { 0.5 } else { 0.0 };
            let phase_progress = phase_start + fraction.unwrap_or(0.0) * 0.5;
            let percent =
                file_start + ((file_end - file_start) as f64 * phase_progress).round() as usize;
            on_progress(
                percent,
                &format!("{phase} {}/{}: {filename}", index + 1, total),
            );
        }) {
            Ok(output) => outputs.push(output),
            Err(error) => errors.push(format!("{}: {error}", input.display())),
        }
        on_progress(
            file_end,
            &format!("Completed {}/{} files", index + 1, total),
        );
    }

    on_progress(98, "Preparing results");
    Ok(BatchResult {
        output_dir,
        outputs,
        errors,
    })
}

fn master_one<F>(input: &Path, output_dir: &Path, mut on_progress: F) -> Result<PathBuf, String>
where
    F: FnMut(&str, Option<f64>),
{
    if !input.is_file() {
        return Err(format!("Input file does not exist: {}", input.display()));
    }
    let duration = probe_audio(input)?;
    let stats = measure_loudness(input, duration, |fraction| {
        on_progress("Analyzing loudness", fraction);
    })?;
    let destination = next_output_path(input, output_dir)?;
    let temporary = temporary_output_path(&destination)?;
    let filter = build_second_pass_filter(&stats);
    let mut command = Command::new("ffmpeg");
    command
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-nostats",
            "-progress",
            "pipe:1",
            "-nostdin",
            "-n",
            "-i",
        ])
        .arg(input)
        .args(["-map", "0:a:0", "-vn", "-af", &filter, "-map_metadata", "0"])
        .args(["-ar", &SAMPLE_RATE.to_string(), "-c:a", "pcm_s24le"])
        .arg(&temporary);
    if let Err(error) = run_ffmpeg_with_progress(&mut command, duration, |fraction| {
        on_progress("Rendering WAV", fraction);
    }) {
        let cleanup = remove_if_exists(&temporary);
        let cleanup_message = cleanup
            .err()
            .map(|cleanup_error| format!(" Temporary cleanup failed: {cleanup_error}"))
            .unwrap_or_default();
        return Err(format!(
            "FFmpeg rendering pass failed: {error}.{cleanup_message}"
        ));
    }
    let metadata = fs::metadata(&temporary)
        .map_err(|error| format!("Could not inspect rendered WAV: {error}"))?;
    if metadata.len() == 0 {
        remove_if_exists(&temporary)?;
        return Err("FFmpeg created an empty WAV file.".to_owned());
    }
    if destination.exists() {
        remove_if_exists(&temporary)?;
        return Err(format!(
            "Refusing to overwrite existing output: {}",
            destination.display()
        ));
    }
    if let Err(error) = fs::hard_link(&temporary, &destination) {
        let cleanup = remove_if_exists(&temporary);
        let cleanup_message = cleanup
            .err()
            .map(|cleanup_error| format!(" Temporary cleanup failed: {cleanup_error}"))
            .unwrap_or_default();
        return Err(format!(
            "Could not finalize output {}: {error}.{cleanup_message}",
            destination.display()
        ));
    }
    fs::remove_file(&temporary)
        .map_err(|error| format!("Could not clean temporary WAV: {error}"))?;
    Ok(destination)
}

fn probe_audio(input: &Path) -> Result<Option<f64>, String> {
    let output = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-select_streams",
            "a:0",
            "-show_entries",
            "stream=codec_type:format=duration",
            "-of",
            "json",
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
    let info: Value = serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("Could not parse ffprobe response: {error}"))?;
    let streams = info
        .get("streams")
        .and_then(Value::as_array)
        .ok_or_else(|| "ffprobe did not report any audio streams.".to_owned())?;
    if streams.is_empty() {
        return Err("This file has no readable audio stream.".to_owned());
    }
    let duration = info
        .get("format")
        .and_then(|format| format.get("duration"))
        .and_then(Value::as_str)
        .and_then(|value| value.parse::<f64>().ok())
        .filter(|value| value.is_finite() && *value > 0.0);
    Ok(duration)
}

fn measure_loudness<F>(
    input: &Path,
    duration: Option<f64>,
    on_progress: F,
) -> Result<LoudnessStats, String>
where
    F: FnMut(Option<f64>),
{
    let filter = format!(
        "{DSP_CHAIN},loudnorm=I={TARGET_LUFS}:TP={TARGET_TRUE_PEAK}:LRA={TARGET_LRA}:print_format=json"
    );
    let mut command = Command::new("ffmpeg");
    command
        .args([
            "-hide_banner",
            "-nostats",
            "-progress",
            "pipe:1",
            "-loglevel",
            "info",
            "-nostdin",
            "-i",
        ])
        .arg(input)
        .args(["-map", "0:a:0", "-vn", "-af", &filter, "-f", "null", "-"]);
    let stderr = run_ffmpeg_with_progress(&mut command, duration, on_progress)
        .map_err(|error| format!("FFmpeg analysis pass failed: {error}"))?;
    let stderr = String::from_utf8_lossy(&stderr);
    let stats = parse_loudness_stats(&stderr)?;
    Ok(stats)
}

fn run_ffmpeg_with_progress<F>(
    command: &mut Command,
    duration: Option<f64>,
    mut on_progress: F,
) -> Result<Vec<u8>, String>
where
    F: FnMut(Option<f64>),
{
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("Could not start FFmpeg: {error}"))?;
    let Some(stdout) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("FFmpeg progress output was unavailable.".to_owned());
    };
    let Some(stderr) = child.stderr.take() else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("FFmpeg diagnostic output was unavailable.".to_owned());
    };
    let stderr_reader = thread::spawn(move || {
        let mut bytes = Vec::new();
        let result = stderr.take(2 * 1024 * 1024).read_to_end(&mut bytes);
        (bytes, result)
    });

    let mut reader = BufReader::new(stdout);
    let mut line = String::new();
    let mut read_error = None;
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => break,
            Ok(_) => {
                let Some((key, value)) = line.trim_end().split_once('=') else {
                    continue;
                };
                if key == "out_time_us" || key == "out_time_ms" {
                    if let Ok(out_time_us) = value.parse::<u64>() {
                        on_progress(progress_fraction(out_time_us, duration));
                    }
                } else if key == "progress" && value == "end" {
                    on_progress(Some(1.0));
                }
            }
            Err(error) => {
                read_error = Some(error);
                break;
            }
        }
    }
    if read_error.is_some() {
        let _ = child.kill();
    }
    let status = child
        .wait()
        .map_err(|error| format!("Could not wait for FFmpeg: {error}"))?;
    let (stderr, stderr_read_result) = stderr_reader
        .join()
        .map_err(|_| "Could not collect FFmpeg diagnostics.".to_owned())?;
    stderr_read_result.map_err(|error| format!("Could not read FFmpeg diagnostics: {error}"))?;
    if let Some(error) = read_error {
        return Err(format!("Could not read FFmpeg progress: {error}"));
    }
    if !status.success() {
        return Err(trimmed_stderr(&stderr));
    }
    on_progress(Some(1.0));
    Ok(stderr)
}

fn progress_fraction(out_time_us: u64, duration: Option<f64>) -> Option<f64> {
    let duration_us = duration? * 1_000_000.0;
    if !duration_us.is_finite() || duration_us <= 0.0 {
        return None;
    }
    Some((out_time_us as f64 / duration_us).clamp(0.0, 1.0))
}

fn parse_loudness_stats(stderr: &str) -> Result<LoudnessStats, String> {
    let key_start = stderr
        .find("\"input_i\"")
        .ok_or_else(|| "FFmpeg did not return loudness measurements.".to_owned())?;
    let json_start = stderr[..key_start]
        .rfind('{')
        .ok_or_else(|| "Could not locate FFmpeg loudness measurements.".to_owned())?;
    let json_end = stderr[key_start..]
        .find('}')
        .map(|offset| key_start + offset + 1)
        .ok_or_else(|| "FFmpeg loudness measurements were incomplete.".to_owned())?;
    let measurement: Value = serde_json::from_str(&stderr[json_start..json_end])
        .map_err(|error| format!("Could not parse FFmpeg loudness measurements: {error}"))?;
    let read = |key: &str| -> Result<f64, String> {
        let value = measurement
            .get(key)
            .and_then(Value::as_str)
            .ok_or_else(|| format!("FFmpeg measurement is missing {key}."))?;
        let parsed = value
            .parse::<f64>()
            .map_err(|error| format!("Invalid FFmpeg measurement {key}: {error}"))?;
        if !parsed.is_finite() {
            return Err(format!(
                "FFmpeg returned a non-finite {key} measurement; the source may be silent."
            ));
        }
        Ok(parsed)
    };
    Ok(LoudnessStats {
        input_i: read("input_i")?,
        input_tp: read("input_tp")?,
        input_lra: read("input_lra")?,
        input_thresh: read("input_thresh")?,
        target_offset: read("target_offset")?,
    })
}

fn build_second_pass_filter(stats: &LoudnessStats) -> String {
    format!(
        "{DSP_CHAIN},loudnorm=I={TARGET_LUFS}:TP={TARGET_TRUE_PEAK}:LRA={TARGET_LRA}:measured_I={:.3}:measured_TP={:.3}:measured_LRA={:.3}:measured_thresh={:.3}:offset={:.3}:linear=true:print_format=summary",
        stats.input_i,
        stats.input_tp,
        stats.input_lra,
        stats.input_thresh,
        stats.target_offset
    )
}

fn next_output_path(input: &Path, output_dir: &Path) -> Result<PathBuf, String> {
    let stem = clean_file_stem(input);
    for suffix in 1..=99_999_u32 {
        let filename = if suffix == 1 {
            format!("{stem}_vocal_master.wav")
        } else {
            format!("{stem}_vocal_master_{suffix}.wav")
        };
        let candidate = output_dir.join(filename);
        if !candidate.exists() {
            return Ok(candidate);
        }
    }
    Err("Could not find an unused output filename.".to_owned())
}

fn clean_file_stem(input: &Path) -> String {
    let stem = input
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("audio");
    let mut cleaned = String::new();
    for character in stem.chars() {
        if character.is_alphanumeric() || matches!(character, '-' | '_' | '.') {
            cleaned.push(character);
        } else if character.is_whitespace() {
            cleaned.push('_');
        }
    }
    let cleaned = cleaned.trim_matches('.');
    if cleaned.is_empty() {
        "audio".to_owned()
    } else {
        cleaned.to_owned()
    }
}

fn temporary_output_path(destination: &Path) -> Result<PathBuf, String> {
    let parent = destination
        .parent()
        .ok_or_else(|| "Output WAV has no parent directory.".to_owned())?;
    let stem = destination
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("audio");
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| format!("System clock is invalid: {error}"))?
        .as_nanos();
    let sequence = TEMP_FILE_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    Ok(parent.join(format!(
        ".{stem}.{}.{}.tmp.wav",
        std::process::id(),
        timestamp + u128::from(sequence)
    )))
}

fn create_batch_output_dir() -> Result<PathBuf, String> {
    let music_dir = music_directory()?;
    let root = music_dir.join("Flowork_Mixes");
    fs::create_dir_all(&root)
        .map_err(|error| format!("Could not create {}: {error}", root.display()))?;
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| format!("System clock is invalid: {error}"))?
        .as_secs();
    for suffix in 0..10_000_u32 {
        let name = if suffix == 0 {
            format!("Batch_{timestamp}")
        } else {
            format!("Batch_{timestamp}_{suffix}")
        };
        let candidate = root.join(name);
        match fs::create_dir(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => {
                return Err(format!("Could not create {}: {error}", candidate.display()));
            }
        }
    }
    Err("Could not find an unused batch output folder.".to_owned())
}

fn music_directory() -> Result<PathBuf, String> {
    let home = env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "The current user's HOME directory is unavailable.".to_owned())?;
    let user_dirs_file = home.join(".config/user-dirs.dirs");
    if let Ok(contents) = fs::read_to_string(&user_dirs_file) {
        let home_string = home.to_string_lossy();
        for line in contents.lines().map(str::trim) {
            let Some(value) = line.strip_prefix("XDG_MUSIC_DIR=") else {
                continue;
            };
            let value = value.trim_matches('"').trim_matches('\'');
            let value = value
                .replace("${HOME}", &home_string)
                .replace("$HOME", &home_string);
            let path = PathBuf::from(value);
            if path.is_absolute() {
                return Ok(path);
            }
        }
    }
    Ok(home.join("Music"))
}

fn open_output_folder(path: &Path) -> Result<(), String> {
    Command::new("xdg-open")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("Could not open output folder {}: {error}", path.display()))
}

fn show_message(kind: &str, message: &str) {
    let option = match kind {
        "info" => "--info",
        "warning" => "--warning",
        _ => "--error",
    };
    match Command::new("zenity")
        .arg(option)
        .arg("--title=Flowork Audio Mastering")
        .arg("--no-wrap")
        .arg(format!("--text={message}"))
        .status()
    {
        Ok(status) if status.success() => {}
        Ok(status) => eprintln!("Could not show result dialog (exit status {status}): {message}"),
        Err(error) => eprintln!("Could not show result dialog: {error}. {message}"),
    }
}

fn trimmed_stderr(stderr: &[u8]) -> String {
    let message = String::from_utf8_lossy(stderr).trim().to_owned();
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

fn remove_if_exists(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("Could not clean {}: {error}", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        build_second_pass_filter, clean_file_stem, next_output_path, progress_fraction,
        LoudnessStats,
    };
    use std::fs;
    use std::path::Path;

    #[test]
    fn output_names_are_cleaned_and_keep_unicode_letters() {
        assert_eq!(
            clean_file_stem(Path::new("Mix vocal final.wav")),
            "Mix_vocal_final"
        );
        assert_eq!(clean_file_stem(Path::new("Lagu_éjà.flac")), "Lagu_éjà");
    }

    #[test]
    fn output_path_selection_never_overwrites_existing_files() {
        let root =
            std::env::temp_dir().join(format!("flowork-vocal-master-test-{}", std::process::id()));
        fs::create_dir_all(&root).expect("create test output directory");
        let existing = root.join("song_vocal_master.wav");
        fs::write(&existing, b"preserve").expect("create existing output");
        let selected = next_output_path(Path::new("song.mp3"), &root).expect("select output");
        assert_eq!(
            selected.file_name().and_then(|name| name.to_str()),
            Some("song_vocal_master_2.wav")
        );
        assert_eq!(
            fs::read(&existing).expect("read existing output"),
            b"preserve"
        );
        fs::remove_dir_all(root).expect("remove test output directory");
    }

    #[test]
    fn second_pass_uses_measurements_for_youtube_loudness() {
        let filter = build_second_pass_filter(&LoudnessStats {
            input_i: -18.0,
            input_tp: -2.0,
            input_lra: 4.0,
            input_thresh: -28.0,
            target_offset: 1.0,
        });
        assert!(filter.contains("measured_I=-18.000"));
        assert!(filter.contains("TP=-1.3"));
        assert!(filter.contains("linear=true"));
        assert!(!filter.contains("allpass="));
        assert!(!filter.contains("asetrate="));
    }

    #[test]
    fn ffmpeg_progress_fraction_is_bounded_and_handles_unknown_duration() {
        assert_eq!(progress_fraction(2_500_000, Some(10.0)), Some(0.25));
        assert_eq!(progress_fraction(12_000_000, Some(10.0)), Some(1.0));
        assert_eq!(progress_fraction(2_500_000, None), None);
        assert_eq!(progress_fraction(2_500_000, Some(0.0)), None);
    }
}
