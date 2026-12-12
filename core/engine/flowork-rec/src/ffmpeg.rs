use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub struct RecorderConfig {
    pub resolution: String, // "1080p", "2K", "4K", "Native"
    pub mode: String,       // "crop" (Center 16:9), "fit" (Scaled Letterbox)
    pub fps: u32,           // 60 or 30
    pub audio: String,      // "desktop", "both", "mic", "mute"
}

impl Default for RecorderConfig {
    fn default() -> Self {
        Self {
            resolution: "1080p".to_string(),
            mode: "crop".to_string(),
            fps: 60,
            audio: "desktop".to_string(),
        }
    }
}

pub fn get_recordings_dir() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_else(|_| "/home/mrflow".to_string());
    let path = PathBuf::from(home).join("Videos").join("Recordings");
    let _ = fs::create_dir_all(&path);
    path
}

pub fn generate_output_path(res: &str) -> PathBuf {
    let dir = get_recordings_dir();
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    // Format timestamp
    let dt = format_timestamp(now);
    let filename = format!("flowork_demo_{}_{}.mp4", dt, res.to_lowercase());
    dir.join(filename)
}

fn format_timestamp(epoch: u64) -> String {
    let sec_in_day = epoch % 86400;
    let hours = sec_in_day / 3600;
    let minutes = (sec_in_day % 3600) / 60;
    let seconds = sec_in_day % 60;
    
    // Simple calendar day approximation for unique filenames
    let days = epoch / 86400;
    format!("D{:05}_{:02}{:02}{:02}", days, hours, minutes, seconds)
}

pub fn check_nvenc_available() -> bool {
    let output = Command::new("ffmpeg")
        .args(["-encoders"])
        .output();
    if let Ok(out) = output {
        let text = String::from_utf8_lossy(&out.stdout);
        text.contains("h264_nvenc")
    } else {
        false
    }
}

pub fn start_recording(config: &RecorderConfig) -> Result<(u32, PathBuf), String> {
    let output_path = generate_output_path(&config.resolution);
    let fps_str = config.fps.to_string();
    let has_nvenc = check_nvenc_available();

    let mut args: Vec<String> = vec![
        "-y".to_string(),
        "-f".to_string(), "x11grab".to_string(),
        "-draw_mouse".to_string(), "1".to_string(),
        "-framerate".to_string(), fps_str,
        "-video_size".to_string(), "2560x1080".to_string(),
        "-i".to_string(), ":0.0".to_string(),
    ];

    // Audio input configuration
    let mut has_audio = false;
    match config.audio.as_str() {
        "desktop" => {
            args.extend_from_slice(&[
                "-f".to_string(), "pulse".to_string(),
                "-i".to_string(), "default".to_string(),
            ]);
            has_audio = true;
        }
        "mic" => {
            args.extend_from_slice(&[
                "-f".to_string(), "pulse".to_string(),
                "-i".to_string(), "alsa_input.pci-0000_00_1f.3.analog-stereo".to_string(),
            ]);
            has_audio = true;
        }
        "both" => {
            args.extend_from_slice(&[
                "-f".to_string(), "pulse".to_string(),
                "-i".to_string(), "default".to_string(),
                "-f".to_string(), "pulse".to_string(),
                "-i".to_string(), "alsa_input.pci-0000_00_1f.3.analog-stereo".to_string(),
                "-filter_complex".to_string(),
                "[1:a][2:a]amix=inputs=2[aout]".to_string(),
                "-map".to_string(), "0:v".to_string(),
                "-map".to_string(), "[aout]".to_string(),
            ]);
            has_audio = true;
        }
        _ => {
            // "mute"
        }
    }

    // Video filter for resolutions
    let mut vf_filters: Vec<String> = Vec::new();
    match config.resolution.to_lowercase().as_str() {
        "1080p" => {
            if config.mode == "crop" {
                // Center 16:9 crop on 2560x1080: offset = (2560-1920)/2 = 320
                vf_filters.push("crop=1920:1080:320:0".to_string());
            } else {
                // Scaled fit into 1920x1080 with black bars
                vf_filters.push("scale=1920:810,pad=1920:1080:0:135:black".to_string());
            }
        }
        "2k" => {
            if config.mode == "crop" {
                vf_filters.push("scale=2560:1440".to_string());
            } else {
                vf_filters.push("scale=2560:1080,pad=2560:1440:0:180:black".to_string());
            }
        }
        "4k" => {
            if config.mode == "crop" {
                vf_filters.push("scale=3840:2160".to_string());
            } else {
                vf_filters.push("scale=3840:1620,pad=3840:2160:0:270:black".to_string());
            }
        }
        "native" | _ => {
            // Full 2560x1080 - no filter needed
        }
    }

    if !vf_filters.is_empty() {
        args.push("-vf".to_string());
        args.push(vf_filters.join(","));
    }

    // Video Codec settings
    if has_nvenc {
        args.extend_from_slice(&[
            "-c:v".to_string(), "h264_nvenc".to_string(),
            "-preset".to_string(), "p5".to_string(),
            "-tune".to_string(), "hq".to_string(),
            "-b:v".to_string(), "16M".to_string(),
            "-maxrate".to_string(), "25M".to_string(),
            "-bufsize".to_string(), "30M".to_string(),
            "-pix_fmt".to_string(), "yuv420p".to_string(),
        ]);
    } else {
        args.extend_from_slice(&[
            "-c:v".to_string(), "libx264".to_string(),
            "-preset".to_string(), "veryfast".to_string(),
            "-crf".to_string(), "18".to_string(),
            "-pix_fmt".to_string(), "yuv420p".to_string(),
        ]);
    }

    // Audio Codec settings
    if has_audio && config.audio != "both" {
        args.extend_from_slice(&[
            "-c:a".to_string(), "aac".to_string(),
            "-b:a".to_string(), "256k".to_string(),
        ]);
    } else if config.audio == "both" {
        args.extend_from_slice(&[
            "-c:a".to_string(), "aac".to_string(),
            "-b:a".to_string(), "256k".to_string(),
        ]);
    }

    // Output destination
    args.push(output_path.to_string_lossy().to_string());

    let child = Command::new("ffmpeg")
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("Failed to spawn ffmpeg: {}", e))?;

    let pid = child.id();
    Ok((pid, output_path))
}

pub fn stop_recording(pid: u32) -> Result<(), String> {
    if pid == 0 {
        return Ok(());
    }

    unsafe {
        // Send SIGINT to allow FFmpeg to write MP4 trailer cleanly
        if libc::kill(pid as i32, libc::SIGINT) != 0 {
            return Err("Failed to send SIGINT to ffmpeg".to_string());
        }
    }

    // Wait for process to exit cleanly
    for _ in 0..40 {
        thread::sleep(Duration::from_millis(100));
        unsafe {
            if libc::kill(pid as i32, 0) != 0 {
                // Process terminated cleanly
                return Ok(());
            }
        }
    }

    // If still running, force terminate
    unsafe {
        let _ = libc::kill(pid as i32, libc::SIGTERM);
    }
    Ok(())
}

pub fn get_file_size_formatted(path: &Path) -> String {
    if let Ok(meta) = fs::metadata(path) {
        let bytes = meta.len();
        if bytes > 1024 * 1024 * 1024 {
            format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
        } else if bytes > 1024 * 1024 {
            format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
        } else {
            format!("{:.0} KB", bytes as f64 / 1024.0)
        }
    } else {
        "0 MB".to_string()
    }
}
