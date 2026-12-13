use std::process::Command;

use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningWindow {
    pub id: String,
    pub title: String,
    pub focused: bool,
}

pub fn list_running_windows() -> Result<Vec<RunningWindow>, String> {
    parse_running_windows(
        &serde_json::to_string(&query_niri_windows()?).map_err(|error| error.to_string())?,
    )
}

pub fn focus_running_window(id: &str) -> Result<(), String> {
    validate_window_id(id)?;
    run_niri_action(&["msg", "action", "focus-window", "--id", id])
        .map_err(|error| format!("Could not focus application window: {}", error))
}

pub fn close_running_window(id: &str) -> Result<(), String> {
    validate_window_id(id)?;
    let windows = query_niri_windows()?;
    let target_exists = windows.iter().any(|window| {
        window
            .get("id")
            .and_then(Value::as_u64)
            .map(|id| id.to_string())
            .as_deref()
            == Some(id)
            && window
                .get("app_id")
                .and_then(Value::as_str)
                .is_some_and(|app_id| !app_id.trim().is_empty())
    });
    if !target_exists {
        return Err("Application window is no longer open.".to_string());
    }

    let previous_focus = windows
        .iter()
        .find(|window| {
            window
                .get("is_focused")
                .and_then(Value::as_bool)
                .unwrap_or(false)
        })
        .and_then(|window| window.get("id").and_then(Value::as_u64))
        .map(|id| id.to_string());

    focus_running_window(id)?;
    let close_result = run_niri_action(&["msg", "action", "close-window"]);

    if let Some(previous_id) = previous_focus.filter(|previous_id| previous_id != id) {
        if let Err(error) = focus_running_window(&previous_id) {
            if close_result.is_ok() {
                return Err(format!(
                    "Window closed, but the previous focus could not be restored: {}",
                    error
                ));
            }
        }
    }

    close_result
}

pub fn display_title(title: &str) -> String {
    let mut chars = title.chars();
    let mut display = chars.by_ref().take(10).collect::<String>();
    if chars.next().is_some() {
        display.pop();
        display.push('…');
    }
    display
}

fn validate_window_id(id: &str) -> Result<(), String> {
    if id.is_empty() || !id.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err("Invalid Niri window id.".to_string());
    }
    Ok(())
}

fn query_niri_windows() -> Result<Vec<Value>, String> {
    let output = Command::new("niri")
        .args(["msg", "--json", "windows"])
        .output()
        .map_err(|error| format!("Could not query Niri windows: {}", error))?;

    if !output.status.success() {
        return Err(format!(
            "Niri window query failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }

    let value: Value = serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("Invalid Niri window data: {}", error))?;
    value
        .as_array()
        .cloned()
        .ok_or_else(|| "Niri window data must be a JSON array.".to_string())
}

fn run_niri_action(args: &[&str]) -> Result<(), String> {
    let output = Command::new("niri")
        .args(args)
        .output()
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}

fn parse_running_windows(raw: &str) -> Result<Vec<RunningWindow>, String> {
    let value: Value = serde_json::from_str(raw)
        .map_err(|error| format!("Invalid Niri window data: {}", error))?;
    let windows = value
        .as_array()
        .ok_or_else(|| "Niri window data must be a JSON array.".to_string())?;

    Ok(windows
        .iter()
        .filter_map(|window| {
            let app_id = window.get("app_id")?.as_str()?.trim();
            if app_id.is_empty() {
                return None;
            }

            let title = window
                .get("title")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|title| !title.is_empty())
                .unwrap_or(app_id);
            let id = window.get("id")?.as_u64()?.to_string();

            Some(RunningWindow {
                id,
                title: title.to_string(),
                focused: window
                    .get("is_focused")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_external_windows_and_omits_the_slint_desktop_surface() {
        let windows = parse_running_windows(
            r#"[
                {"id": 1, "title": "Flowork Desktop Preview", "app_id": null, "is_focused": false},
                {"id": 7, "title": "Editor", "app_id": "code", "is_focused": true},
                {"id": 8, "title": "", "app_id": "Alacritty", "is_focused": false}
            ]"#,
        )
        .unwrap();

        assert_eq!(
            windows,
            vec![
                RunningWindow {
                    id: "7".to_string(),
                    title: "Editor".to_string(),
                    focused: true,
                },
                RunningWindow {
                    id: "8".to_string(),
                    title: "Alacritty".to_string(),
                    focused: false,
                },
            ]
        );
    }

    #[test]
    fn rejects_invalid_window_data() {
        assert!(parse_running_windows("not json").is_err());
        assert!(parse_running_windows("{}").is_err());
    }

    #[test]
    fn refuses_non_numeric_window_ids() {
        assert!(validate_window_id("1; id").is_err());
        assert!(validate_window_id("12").is_ok());
    }

    #[test]
    fn limits_running_app_titles_to_ten_characters() {
        assert_eq!(display_title("Firefox"), "Firefox");
        assert_eq!(display_title("Visual Studio Code"), "Visual St…");
        assert_eq!(
            display_title("🔥🔥🔥🔥🔥🔥🔥🔥🔥🔥🔥"),
            "🔥🔥🔥🔥🔥🔥🔥🔥🔥…"
        );
    }
}
