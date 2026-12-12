mod dialog;
mod done_dialog;
mod ffmpeg;
mod gtk_sys;
mod hud;
mod state;

use ffmpeg::{RecorderConfig, start_recording, stop_recording};
use state::RecordingState;
use std::env;
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

#[allow(dead_code)]
fn print_usage() {
    println!("Flowork Screen Studio (flowork-rec)");
    println!("Usage:");
    println!("  flowork-rec                   # Toggle / Open Resolution Dialog");
    println!("  flowork-rec --stop            # Stop active recording");
    println!("  flowork-rec --status          # Check recording status");
    println!("  flowork-rec --start [options] # Start recording directly");
    println!("Options for --start:");
    println!("  --resolution <1080p|2k|4k|native>");
    println!("  --mode <crop|fit>");
    println!("  --fps <60|30>");
    println!("  --audio <desktop|both|mic|mute>");
}

fn main() {
    let args: Vec<String> = env::args().collect();

    // 1. Check --status
    if args.iter().any(|a| a == "--status") {
        if let Some(st) = RecordingState::load() {
            println!("{}", serde_json::to_string_pretty(&st).unwrap_or_default());
        } else {
            println!("{{\"is_recording\": false}}");
        }
        return;
    }

    // 2. Check --stop
    if args.iter().any(|a| a == "--stop") {
        if let Some(st) = RecordingState::load() {
            println!("Stopping active recording (PID: {})...", st.ffmpeg_pid);
            let _ = stop_recording(st.ffmpeg_pid);
            if st.hud_pid > 0 {
                unsafe {
                    let _ = libc::kill(st.hud_pid as i32, libc::SIGTERM);
                }
            }
            RecordingState::clear();
            println!("Recording stopped.");
            done_dialog::show_done_dialog(&st.output_file, &st.resolution);
        } else {
            println!("No active recording session found.");
        }
        return;
    }

    // 3. Check --done
    if let Some(_idx) = args.iter().position(|a| a == "--done") {
        let file = get_arg_val(&args, "--file").unwrap_or_default();
        let res = get_arg_val(&args, "--resolution").unwrap_or_else(|| "1080p".to_string());
        done_dialog::show_done_dialog(&file, &res);
        return;
    }

    // 4. Check --hud
    if args.iter().any(|a| a == "--hud") {
        let ffmpeg_pid: u32 = get_arg_val(&args, "--ffmpeg-pid")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        let res = get_arg_val(&args, "--resolution").unwrap_or_else(|| "1080p".to_string());
        let fps: u32 = get_arg_val(&args, "--fps")
            .and_then(|s| s.parse().ok())
            .unwrap_or(60);
        let file_str = get_arg_val(&args, "--file").unwrap_or_default();
        let file_path = PathBuf::from(file_str);

        hud::run_hud(ffmpeg_pid, res, fps, file_path);
        return;
    }

    // 5. Check --start
    if args.iter().any(|a| a == "--start") {
        let res = get_arg_val(&args, "--resolution").unwrap_or_else(|| "1080p".to_string());
        let mode = get_arg_val(&args, "--mode").unwrap_or_else(|| "crop".to_string());
        let fps: u32 = get_arg_val(&args, "--fps")
            .and_then(|s| s.parse().ok())
            .unwrap_or(60);
        let audio = get_arg_val(&args, "--audio").unwrap_or_else(|| "desktop".to_string());

        let cfg = RecorderConfig {
            resolution: res.clone(),
            mode: mode.clone(),
            fps,
            audio: audio.clone(),
        };

        match start_recording(&cfg) {
            Ok((ffmpeg_pid, out_path)) => {
                let start_time = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs();

                // Spawn HUD process
                let current_exe = env::current_exe().unwrap_or_else(|_| "flowork-rec".into());
                let hud_child = Command::new(current_exe)
                    .args([
                        "--hud",
                        "--ffmpeg-pid", &ffmpeg_pid.to_string(),
                        "--resolution", &res,
                        "--fps", &fps.to_string(),
                        "--file", &out_path.to_string_lossy(),
                    ])
                    .spawn();

                let hud_pid = hud_child.map(|c| c.id()).unwrap_or(0);

                let state = RecordingState::new(
                    ffmpeg_pid,
                    hud_pid,
                    start_time,
                    res,
                    fps,
                    mode,
                    audio,
                    out_path.to_string_lossy().to_string(),
                );
                state.save();
                println!("Recording started successfully (FFmpeg PID: {}, HUD PID: {})", ffmpeg_pid, hud_pid);
            }
            Err(e) => {
                eprintln!("Failed to start recording: {}", e);
            }
        }
        return;
    }

    // 6. Default invocation (no args): Toggle behavior!
    if let Some(st) = RecordingState::load() {
        // Already recording -> STOP it!
        println!("Recording is currently active. Stopping session...");
        let _ = stop_recording(st.ffmpeg_pid);
        if st.hud_pid > 0 {
            unsafe {
                let _ = libc::kill(st.hud_pid as i32, libc::SIGTERM);
            }
        }
        RecordingState::clear();
        done_dialog::show_done_dialog(&st.output_file, &st.resolution);
    } else {
        // Not recording -> Show Resolution Selection Dialog!
        dialog::show_selection_dialog();
    }
}

fn get_arg_val(args: &[String], flag: &str) -> Option<String> {
    if let Some(pos) = args.iter().position(|a| a == flag) {
        if pos + 1 < args.len() {
            return Some(args[pos + 1].clone());
        }
    }
    None
}
