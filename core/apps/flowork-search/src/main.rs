use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};

use slint::{ModelRc, SharedString, VecModel};

slint::include_modules!();

#[derive(Clone)]
struct DesktopApp {
    name: String,
    exec: String,
}

fn desktop_entry_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = env::var_os("HOME").map(PathBuf::from) {
        dirs.push(home.join(".local/share/applications"));
    }
    dirs.push(PathBuf::from("/usr/local/share/applications"));
    dirs.push(PathBuf::from("/usr/share/applications"));
    dirs
}

fn parse_desktop_file(path: &Path) -> Option<DesktopApp> {
    let mut in_desktop_entry = false;
    let mut name = None;
    let mut exec = None;
    let mut nodisplay = false;

    for line in fs::read_to_string(path).ok()?.lines() {
        let line = line.trim();
        if line == "[Desktop Entry]" {
            in_desktop_entry = true;
            continue;
        }
        if line.starts_with('[') {
            in_desktop_entry = false;
            continue;
        }
        if !in_desktop_entry {
            continue;
        }
        if let Some(value) = line.strip_prefix("Name=") {
            name.get_or_insert_with(|| value.trim().to_string());
        } else if let Some(value) = line.strip_prefix("Exec=") {
            exec.get_or_insert_with(|| value.trim().to_string());
        } else if line == "NoDisplay=true" || line == "Hidden=true" {
            nodisplay = true;
        }
    }

    if nodisplay {
        return None;
    }
    Some(DesktopApp {
        name: name?,
        exec: exec?,
    })
}

fn load_apps(query: &str) -> Vec<DesktopApp> {
    let mut apps = BTreeMap::<String, DesktopApp>::new();
    for dir in desktop_entry_dirs() {
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|value| value.to_str()) != Some("desktop") {
                continue;
            }
            if let Some(app) = parse_desktop_file(&path) {
                apps.entry(app.name.to_lowercase()).or_insert(app);
            }
        }
    }

    let query = query.trim().to_lowercase();
    apps.into_values()
        .filter(|app| query.is_empty() || app.name.to_lowercase().contains(&query))
        .take(100)
        .collect()
}

fn app_model(apps: &[DesktopApp]) -> ModelRc<AppEntry> {
    let entries = apps.iter().map(|app| AppEntry {
        name: SharedString::from(app.name.as_str()),
        exec: SharedString::from(app.exec.as_str()),
    }).collect::<Vec<_>>();
    ModelRc::new(VecModel::from(entries))
}

fn executable_from_exec(exec: &str) -> Option<String> {
    let exec = exec.trim();
    let first = exec.split_whitespace().next()?;
    if first.is_empty() || first.starts_with('%') {
        return None;
    }
    Some(first.trim_matches('"').trim_matches('\'').to_string())
}

fn main() -> Result<(), slint::PlatformError> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!("Flowork Search - Slint application launcher");
        return Ok(());
    }

    let ui = MainWindow::new()?;
    let apps = Arc::new(Mutex::new(load_apps("")));
    ui.set_apps(app_model(&apps.lock().unwrap()));

    let ui_handle = ui.as_weak();
    let apps_handle = Arc::clone(&apps);
    ui.on_query_changed(move |query| {
        let filtered = load_apps(query.as_str());
        *apps_handle.lock().unwrap() = filtered.clone();
        if let Some(ui) = ui_handle.upgrade() {
            ui.set_apps(app_model(&filtered));
        }
    });

    let ui_handle = ui.as_weak();
    let apps_handle = Arc::clone(&apps);
    ui.on_launch_app(move |index| {
        let apps = apps_handle.lock().unwrap();
        let Some(app) = apps.get(index as usize) else {
            return;
        };
        let Some(executable) = executable_from_exec(&app.exec) else {
            return;
        };
        let _ = Command::new(executable).spawn();
        if let Some(ui) = ui_handle.upgrade() {
            let _ = ui.hide();
        }
    });

    ui.run()
}
