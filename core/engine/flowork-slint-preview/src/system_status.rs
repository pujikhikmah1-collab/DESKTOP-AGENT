use chrono::Local;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostStatusSnapshot {
    pub clock_text: String,
    pub wifi_label: String,
    pub wifi_connected: bool,
    pub wifi_is_placeholder: bool,
    pub volume_percent: i32,
    pub volume_label: String,
    pub volume_is_placeholder: bool,
    pub battery_percent: i32,
    pub battery_label: String,
    pub battery_is_placeholder: bool,
}

/// Collects real system status where available via Linux sysfs and local clock,
/// and explicitly flags any value that still uses a placeholder backend.
pub fn read_system_status() -> HostStatusSnapshot {
    let clock_text = Local::now().format("%H:%M").to_string();

    let (wifi_connected, wifi_label, wifi_is_placeholder) =
        read_wifi_sysfs().unwrap_or_else(|| (true, "Connected [placeholder]".to_string(), true));

    // Audio daemon (PipeWire / PulseAudio) is not connected in this preview crate.
    let volume_percent = 68;
    let volume_label = format!(
        "{}% [placeholder - PipeWire/PulseAudio belum terhubung]",
        volume_percent
    );
    let volume_is_placeholder = true;

    let (battery_percent, battery_label, battery_is_placeholder) =
        read_battery_sysfs().unwrap_or_else(|| (82, "82% [placeholder]".to_string(), true));

    HostStatusSnapshot {
        clock_text,
        wifi_label,
        wifi_connected,
        wifi_is_placeholder,
        volume_percent,
        volume_label,
        volume_is_placeholder,
        battery_percent,
        battery_label,
        battery_is_placeholder,
    }
}

fn read_battery_sysfs() -> Option<(i32, String, bool)> {
    let base = Path::new("/sys/class/power_supply");
    let entries = fs::read_dir(base).ok()?;

    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("BAT") {
            continue;
        }
        let dir = entry.path();
        let cap_raw = fs::read_to_string(dir.join("capacity")).ok()?;
        let percent = parse_percent_clamped(&cap_raw)?;
        let state = fs::read_to_string(dir.join("status"))
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|_| "Unknown".to_string());
        return Some((percent, format!("{}% ({})", percent, state), false));
    }

    None
}

fn read_wifi_sysfs() -> Option<(bool, String, bool)> {
    let base = Path::new("/sys/class/net");
    let entries = fs::read_dir(base).ok()?;

    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let wireless_dir = entry.path().join("wireless");
        if !name.starts_with("wl") && !wireless_dir.exists() {
            continue;
        }
        let operstate = fs::read_to_string(entry.path().join("operstate"))
            .map(|s| s.trim().to_string())
            .unwrap_or_else(|_| "unknown".to_string());
        let connected = operstate.eq_ignore_ascii_case("up");
        let label = if connected {
            format!("{} (up)", name)
        } else {
            format!("{} ({})", name, operstate)
        };
        return Some((connected, label, false));
    }

    None
}

pub fn parse_percent_clamped(raw: &str) -> Option<i32> {
    let parsed: i32 = raw.trim().parse().ok()?;
    Some(parsed.clamp(0, 100))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_battery_percentage_values() {
        assert_eq!(parse_percent_clamped("85\n"), Some(85));
        assert_eq!(parse_percent_clamped("140"), Some(100));
        assert_eq!(parse_percent_clamped("-5"), Some(0));
        assert_eq!(parse_percent_clamped("invalid"), None);
    }

    #[test]
    fn snapshot_formats_clock_and_marks_unwired_volume_as_placeholder() {
        let snap = read_system_status();
        assert_eq!(snap.clock_text.len(), 5);
        assert!(snap.clock_text.contains(':'));
        assert!(snap.volume_is_placeholder);
        assert!(snap.volume_label.contains("placeholder"));
    }
}
