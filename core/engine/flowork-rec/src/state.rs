use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

const STATE_FILE: &str = "/dev/shm/flowork-rec.state";

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct RecordingState {
    pub is_recording: bool,
    pub ffmpeg_pid: u32,
    pub hud_pid: u32,
    pub start_time: u64,
    pub resolution: String,
    pub fps: u32,
    pub mode: String,
    pub audio: String,
    pub output_file: String,
}

impl RecordingState {
    pub fn new(
        ffmpeg_pid: u32,
        hud_pid: u32,
        start_time: u64,
        resolution: String,
        fps: u32,
        mode: String,
        audio: String,
        output_file: String,
    ) -> Self {
        Self {
            is_recording: true,
            ffmpeg_pid,
            hud_pid,
            start_time,
            resolution,
            fps,
            mode,
            audio,
            output_file,
        }
    }

    pub fn load() -> Option<Self> {
        if !Path::new(STATE_FILE).exists() {
            return None;
        }
        let data = fs::read_to_string(STATE_FILE).ok()?;
        let state: RecordingState = serde_json::from_str(&data).ok()?;
        
        // Check if ffmpeg_pid is actually alive
        if state.is_recording && state.ffmpeg_pid > 0 {
            unsafe {
                if libc::kill(state.ffmpeg_pid as i32, 0) != 0 {
                    // Process is dead, clean up stale state
                    let _ = fs::remove_file(STATE_FILE);
                    return None;
                }
            }
        }
        Some(state)
    }

    pub fn save(&self) -> bool {
        if let Ok(data) = serde_json::to_string_pretty(self) {
            fs::write(STATE_FILE, data).is_ok()
        } else {
            false
        }
    }

    pub fn clear() {
        let _ = fs::remove_file(STATE_FILE);
    }
}
