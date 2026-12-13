use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppItem {
    pub id: String,
    pub name: String,
    pub category: String,
    pub description: String,
    pub program: String,
    pub args: Vec<String>,
    pub is_internal_file_browser: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchOutcome {
    OpenFileBrowser,
    Spawned(String),
}

pub fn load_application_catalog() -> Vec<AppItem> {
    let mut apps = default_catalog();
    let mut seen_ids: HashSet<String> = apps.iter().map(|a| a.id.clone()).collect();

    for dir in desktop_entry_dirs() {
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                    continue;
                }
                if let Some(app) = parse_desktop_file(&path) {
                    if seen_ids.insert(app.id.clone()) {
                        apps.push(app);
                    }
                }
            }
        }
    }

    apps.sort_by(|a, b| {
        b.is_internal_file_browser
            .cmp(&a.is_internal_file_browser)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    apps
}

pub fn filter_apps(catalog: &[AppItem], query: &str, category: &str) -> Vec<AppItem> {
    let q = query.trim().to_lowercase();
    let all_categories = category.is_empty() || category.eq_ignore_ascii_case("All Apps");

    catalog
        .iter()
        .filter(|app| {
            let category_match = all_categories || app.category.eq_ignore_ascii_case(category);
            if !category_match {
                return false;
            }
            if q.is_empty() {
                return true;
            }
            app.name.to_lowercase().contains(&q)
                || app.description.to_lowercase().contains(&q)
                || app.category.to_lowercase().contains(&q)
                || app.program.to_lowercase().contains(&q)
        })
        .cloned()
        .collect()
}

/// Launches an application directly via `Command::new(program).args(args)`.
/// Never passes user input through a shell (`sh -c`).
pub fn launch_application(app: &AppItem) -> Result<LaunchOutcome, String> {
    if app.is_internal_file_browser {
        return Ok(LaunchOutcome::OpenFileBrowser);
    }

    if app.program.trim().is_empty() {
        return Err(format!(
            "Application '{}' has no executable configured.",
            app.name
        ));
    }

    // Reject shell metacharacters in the executable path/name
    if app
        .program
        .chars()
        .any(|c| matches!(c, ';' | '|' | '&' | '$' | '`' | '\n' | '\r'))
    {
        return Err(format!(
            "Refused to launch '{}': executable contains unsafe characters.",
            app.name
        ));
    }

    Command::new(&app.program)
        .args(&app.args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| LaunchOutcome::Spawned(app.name.clone()))
        .map_err(|err| format!("Could not launch '{}' ({}): {}", app.name, app.program, err))
}

fn default_catalog() -> Vec<AppItem> {
    vec![
        AppItem {
            id: "flowork-files".to_string(),
            name: "Flowork Files".to_string(),
            category: "System".to_string(),
            description: "Built-in Slint file browser with Copy, Cut, Paste, and Delete"
                .to_string(),
            program: String::new(),
            args: Vec::new(),
            is_internal_file_browser: true,
        },
        AppItem {
            id: "terminal-foot".to_string(),
            name: "Terminal".to_string(),
            category: "System".to_string(),
            description: "System terminal emulator (foot)".to_string(),
            program: "foot".to_string(),
            args: Vec::new(),
            is_internal_file_browser: false,
        },
        AppItem {
            id: "system-monitor".to_string(),
            name: "System Monitor".to_string(),
            category: "System".to_string(),
            description: "Process and resource monitor (btop)".to_string(),
            program: "btop".to_string(),
            args: Vec::new(),
            is_internal_file_browser: false,
        },
        AppItem {
            id: "calculator".to_string(),
            name: "Calculator".to_string(),
            category: "Tools".to_string(),
            description: "Desktop calculator utility".to_string(),
            program: "gnome-calculator".to_string(),
            args: Vec::new(),
            is_internal_file_browser: false,
        },
        AppItem {
            id: "archive-manager".to_string(),
            name: "Archive Manager".to_string(),
            category: "Tools".to_string(),
            description: "Inspect and extract compressed archives".to_string(),
            program: "file-roller".to_string(),
            args: Vec::new(),
            is_internal_file_browser: false,
        },
        AppItem {
            id: "code-editor".to_string(),
            name: "Code Studio".to_string(),
            category: "Developer".to_string(),
            description: "Source code editor (code)".to_string(),
            program: "code".to_string(),
            args: Vec::new(),
            is_internal_file_browser: false,
        },
        AppItem {
            id: "helix-editor".to_string(),
            name: "Helix Editor".to_string(),
            category: "Developer".to_string(),
            description: "Modal terminal code editor (hx)".to_string(),
            program: "hx".to_string(),
            args: Vec::new(),
            is_internal_file_browser: false,
        },
        AppItem {
            id: "gimp".to_string(),
            name: "GIMP".to_string(),
            category: "Creative".to_string(),
            description: "Raster graphics and photo editor".to_string(),
            program: "gimp".to_string(),
            args: Vec::new(),
            is_internal_file_browser: false,
        },
        AppItem {
            id: "inkscape".to_string(),
            name: "Inkscape".to_string(),
            category: "Creative".to_string(),
            description: "Vector illustration and SVG studio".to_string(),
            program: "inkscape".to_string(),
            args: Vec::new(),
            is_internal_file_browser: false,
        },
        AppItem {
            id: "blender".to_string(),
            name: "Blender".to_string(),
            category: "Creative".to_string(),
            description: "3D modeling, rendering, and animation suite".to_string(),
            program: "blender".to_string(),
            args: Vec::new(),
            is_internal_file_browser: false,
        },
    ]
}

fn desktop_entry_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(home) = std::env::var("HOME") {
        dirs.push(PathBuf::from(home).join(".local/share/applications"));
    }
    dirs.push(PathBuf::from("/usr/share/applications"));
    dirs
}

fn parse_desktop_file(path: &Path) -> Option<AppItem> {
    let content = fs::read_to_string(path).ok()?;
    let mut in_desktop_entry = false;
    let mut name: Option<String> = None;
    let mut comment: Option<String> = None;
    let mut exec_raw: Option<String> = None;
    let mut categories_raw: Option<String> = None;
    let mut no_display = false;
    let mut entry_type: Option<String> = None;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_desktop_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_desktop_entry {
            continue;
        }
        if let Some((key, value)) = line.split_once('=') {
            match key.trim() {
                "Type" => entry_type = Some(value.trim().to_string()),
                "Name" if name.is_none() => name = Some(value.trim().to_string()),
                "Comment" if comment.is_none() => comment = Some(value.trim().to_string()),
                "Exec" if exec_raw.is_none() => exec_raw = Some(value.trim().to_string()),
                "Categories" if categories_raw.is_none() => {
                    categories_raw = Some(value.trim().to_string());
                }
                "NoDisplay" | "Hidden" => {
                    if value.trim().eq_ignore_ascii_case("true") {
                        no_display = true;
                    }
                }
                _ => {}
            }
        }
    }

    if no_display || entry_type.as_deref() != Some("Application") {
        return None;
    }

    let name = name?;
    let (program, args) = parse_exec_tokens(exec_raw.as_deref()?)?;
    let category = map_desktop_category(categories_raw.as_deref().unwrap_or_default());
    let id = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(&name)
        .to_lowercase();

    Some(AppItem {
        id,
        name,
        category: category.to_string(),
        description: comment.unwrap_or_else(|| format!("Launch {}", program)),
        program,
        args,
        is_internal_file_browser: false,
    })
}

pub fn parse_exec_tokens(exec: &str) -> Option<(String, Vec<String>)> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_single = false;
    let mut in_double = false;

    for ch in exec.chars() {
        match ch {
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            c if c.is_whitespace() && !in_single && !in_double => {
                if !current.is_empty() {
                    tokens.push(std::mem::take(&mut current));
                }
            }
            c => current.push(c),
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }

    // Strip freedesktop field codes (%u, %U, %f, %F, %i, %c, %k, etc.)
    let cleaned: Vec<String> = tokens
        .into_iter()
        .filter(|tok| !(tok.starts_with('%') && tok.len() == 2))
        .collect();

    let mut iter = cleaned.into_iter();
    let program = iter.next()?;
    let args: Vec<String> = iter.collect();
    Some((program, args))
}

fn map_desktop_category(raw: &str) -> &'static str {
    let lower = raw.to_lowercase();
    if lower.contains("development") || lower.contains("ide") || lower.contains("debugger") {
        "Developer"
    } else if lower.contains("graphics")
        || lower.contains("audiovideo")
        || lower.contains("audio")
        || lower.contains("video")
        || lower.contains("photography")
    {
        "Creative"
    } else if lower.contains("system") || lower.contains("settings") || lower.contains("monitor") {
        "System"
    } else {
        "Tools"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_by_category_and_search_query() {
        let catalog = default_catalog();
        let dev_apps = filter_apps(&catalog, "", "Developer");
        assert!(!dev_apps.is_empty());
        assert!(dev_apps.iter().all(|a| a.category == "Developer"));

        let matches = filter_apps(&catalog, "flowork", "All Apps");
        assert_eq!(matches.len(), 1);
        assert!(matches[0].is_internal_file_browser);
    }

    #[test]
    fn parses_desktop_exec_without_field_codes() {
        let parsed = parse_exec_tokens("/usr/bin/code --new-window %F").expect("should parse");
        assert_eq!(parsed.0, "/usr/bin/code");
        assert_eq!(parsed.1, vec!["--new-window"]);
    }

    #[test]
    fn rejects_unsafe_shell_metacharacters_in_program() {
        let bad = AppItem {
            id: "bad".into(),
            name: "Bad App".into(),
            category: "Tools".into(),
            description: String::new(),
            program: "echo; rm -rf /".into(),
            args: Vec::new(),
            is_internal_file_browser: false,
        };
        let err = launch_application(&bad).unwrap_err();
        assert!(err.contains("unsafe characters"));
    }

    #[test]
    fn internal_file_browser_returns_internal_outcome() {
        let files = default_catalog()
            .into_iter()
            .find(|a| a.is_internal_file_browser)
            .expect("Flowork Files entry exists");
        assert_eq!(
            launch_application(&files),
            Ok(LaunchOutcome::OpenFileBrowser)
        );
    }
}
