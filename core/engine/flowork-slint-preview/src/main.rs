mod agent;
mod context_menu;
mod file_browser;
mod launcher;
mod system_status;
mod window_tracker;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use slint::{Color, Image, ModelRc, SharedString, Timer, TimerMode, VecModel};

use crate::agent::{
    build_agent_profiles, build_tool_statuses, default_flow_presets, AgentController, MessageRole,
    RouterTab,
};
use crate::context_menu::{
    build_empty_area_context_menu, build_item_context_menu, build_open_with_submenu,
    build_tags_submenu, next_enabled_index, ContextMenuKind, MenuAction, MenuContextState,
};
use crate::file_browser::{
    apply_item_click, apply_right_click_selection, build_breadcrumbs, build_preview_info,
    clear_tags, compress_entries_tar_gz, config_dir, copy_path_to_clipboard, create_new_folder,
    create_symlink_for, default_places, duplicate_entries, extract_archive_here, home_directory,
    list_directory_filtered, load_favorites, load_tags, move_to_trash, open_terminal_in_dir,
    open_with_default_app, open_with_program, paste_entries, read_local_storage, rename_entry,
    run_safe_preview, summarize_tags, toggle_favorite, toggle_tag, ClipboardMode, ClipboardPayload,
    ConflictPolicy, FavoriteEntry, FsEntry, PasteOutcome, PendingDeleteState, PlaceEntry,
    SortField, StorageEntry, ToolCapabilities, ViewMode,
};
use crate::launcher::{
    filter_apps, launch_application, load_application_catalog, AppItem, LaunchOutcome,
};
use crate::system_status::{
    read_system_status, read_volume_status, set_system_volume, toggle_system_mute,
    HostStatusSnapshot,
};
use crate::window_tracker::{
    close_running_window, display_title, focus_running_window, list_running_windows, RunningWindow,
};

slint::include_modules!();

struct LauncherState {
    catalog: Vec<AppItem>,
    filtered: Vec<AppItem>,
    query: String,
    category: String,
}

struct FileManagerState {
    config_root: PathBuf,
    caps: ToolCapabilities,
    current_dir: PathBuf,
    entries: Vec<FsEntry>,
    selected_paths: Vec<PathBuf>,
    anchor_index: Option<usize>,
    folder_search: String,
    view_mode: ViewMode,
    sort_field: SortField,
    sort_asc: bool,
    show_hidden: bool,
    active_tag_filter: Option<String>,
    places: Vec<PlaceEntry>,
    storage: Vec<StorageEntry>,
    favorites: Vec<FavoriteEntry>,
    tag_map: BTreeMap<PathBuf, Vec<(String, String)>>,
    clipboard: Option<ClipboardPayload>,
    pending_delete: PendingDeleteState,
    pending_rename_target: Option<PathBuf>,
    context_menu: MenuContextState,
}

fn parse_hex_color(hex: &str) -> Color {
    let trimmed = hex.trim_start_matches('#');
    if trimmed.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&trimmed[0..2], 16),
            u8::from_str_radix(&trimmed[2..4], 16),
            u8::from_str_radix(&trimmed[4..6], 16),
        ) {
            return Color::from_rgb_u8(r, g, b);
        }
    }
    Color::from_rgb_u8(76, 217, 235)
}

fn systemctl_verb(action: &str) -> Result<&'static str, &'static str> {
    match action {
        "restart" => Ok("reboot"),
        "shutdown" => Ok("poweroff"),
        _ => Err("Unsupported power action."),
    }
}

fn check_power_action_allowed(nested_shell: bool) -> Result<(), &'static str> {
    if nested_shell {
        Err("Power actions are disabled in nested shell mode.")
    } else {
        Ok(())
    }
}

fn request_power_action(action: &str) -> Result<(), String> {
    check_power_action_allowed(std::env::var_os("FLOWORK_NESTED_SHELL").is_some())
        .map_err(str::to_string)?;
    let verb = systemctl_verb(action).map_err(str::to_string)?;
    let output = Command::new("systemctl")
        .arg(verb)
        .stdin(Stdio::null())
        .output()
        .map_err(|err| format!("Could not start systemctl: {}", err))?;

    if output.status.success() {
        return Ok(());
    }

    let detail = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if detail.is_empty() {
        Err(format!("systemctl {} failed.", verb))
    } else {
        Err(format!("systemctl {} failed: {}", verb, detail))
    }
}

fn to_slint_running_apps(windows: &[RunningWindow]) -> ModelRc<RunningAppEntry> {
    let entries = windows
        .iter()
        .map(|window| RunningAppEntry {
            window_id: SharedString::from(window.id.as_str()),
            title: SharedString::from(display_title(&window.title)),
            focused: window.focused,
        })
        .collect::<Vec<_>>();
    ModelRc::new(VecModel::from(entries))
}

fn sync_running_apps(ui: &MainWindow) {
    match list_running_windows() {
        Ok(windows) => ui.set_running_apps(to_slint_running_apps(&windows)),
        Err(error) => eprintln!("[Flowork window tracker] {}", error),
    }
}

fn to_slint_app_model(items: &[AppItem]) -> ModelRc<AppEntry> {
    let entries: Vec<AppEntry> = items
        .iter()
        .map(|app| AppEntry {
            id: SharedString::from(app.id.as_str()),
            name: SharedString::from(app.name.as_str()),
            category: SharedString::from(app.category.as_str()),
            description: SharedString::from(app.description.as_str()),
            exec_display: SharedString::from(app.program.as_str()),
            is_internal_file_browser: app.is_internal_file_browser,
        })
        .collect();
    ModelRc::new(VecModel::from(entries))
}

fn to_slint_menu_model(items: &[MenuAction]) -> ModelRc<ContextMenuEntry> {
    let entries: Vec<ContextMenuEntry> = items
        .iter()
        .map(|item| ContextMenuEntry {
            id: SharedString::from(item.id.as_str()),
            label: SharedString::from(item.label.as_str()),
            shortcut: SharedString::from(item.shortcut.as_str()),
            enabled: item.enabled,
            danger: item.danger,
            separator_after: item.separator_after,
            checked: item.checked,
            reason: SharedString::from(item.reason.as_str()),
            has_submenu: item.has_submenu,
        })
        .collect();
    ModelRc::new(VecModel::from(entries))
}

fn to_slint_file_entry(idx: usize, entry: &FsEntry, selected: bool) -> FileEntry {
    FileEntry {
        index: idx as i32,
        name: SharedString::from(entry.name.as_str()),
        full_path: SharedString::from(entry.full_path.to_string_lossy().as_ref()),
        is_dir: entry.is_dir,
        is_symlink: entry.is_symlink,
        size_display: SharedString::from(entry.size_display.as_str()),
        type_label: SharedString::from(entry.type_label.as_str()),
        icon_kind: SharedString::from(entry.icon_kind.as_str()),
        spatial_group: SharedString::from(entry.spatial_group.as_str()),
        modified_display: SharedString::from(entry.modified_display.as_str()),
        selected,
    }
}

fn apply_system_status(ui: &MainWindow, snap: HostStatusSnapshot) {
    ui.set_system_status(SystemStatusData {
        clock_text: SharedString::from(snap.clock_text),
        wifi_label: SharedString::from(snap.wifi_label),
        wifi_connected: snap.wifi_connected,
        wifi_is_placeholder: snap.wifi_is_placeholder,
        volume_percent: snap.volume_percent,
        volume_label: SharedString::from(snap.volume_label),
        volume_muted: snap.volume_muted,
        volume_is_placeholder: snap.volume_is_placeholder,
        volume_control_error: SharedString::default(),
        battery_percent: snap.battery_percent,
        battery_label: SharedString::from(snap.battery_label),
        battery_is_placeholder: snap.battery_is_placeholder,
    });
}

fn refresh_system_status_async(ui_weak: slint::Weak<MainWindow>, refreshing: Arc<AtomicBool>) {
    if refreshing
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }

    std::thread::spawn(move || {
        let snapshot = read_system_status();
        let refreshing_on_ui_thread = Arc::clone(&refreshing);
        if slint::invoke_from_event_loop(move || {
            if let Some(ui) = ui_weak.upgrade() {
                apply_system_status(&ui, snapshot);
            }
            refreshing_on_ui_thread.store(false, Ordering::Release);
        })
        .is_err()
        {
            refreshing.store(false, Ordering::Release);
        }
    });
}

fn sync_volume_status(ui: &MainWindow) {
    let volume = read_volume_status();
    let mut status = ui.get_system_status();
    status.volume_percent = volume.percent;
    status.volume_label = SharedString::from(volume.label);
    status.volume_muted = volume.muted;
    status.volume_is_placeholder = volume.is_placeholder;
    status.volume_control_error = SharedString::default();
    ui.set_system_status(status);
}

fn set_volume_control_error(ui: &MainWindow, error: String) {
    let mut status = ui.get_system_status();
    status.volume_control_error = SharedString::from(error);
    ui.set_system_status(status);
}

fn sync_launcher_ui(ui: &MainWindow, state: &mut LauncherState) {
    state.filtered = filter_apps(&state.catalog, &state.query, &state.category);
    ui.set_filtered_apps(to_slint_app_model(&state.filtered));
    ui.set_selected_app_index(0);
}

fn sync_context_menu_ui(ui: &MainWindow, state: &FileManagerState) {
    ui.set_context_menu_open(state.context_menu.open);
    ui.set_context_menu_items(to_slint_menu_model(&state.context_menu.items));
    ui.set_context_menu_active_index(state.context_menu.active_index as i32);
    ui.set_context_submenu_open(state.context_menu.submenu_open);
    ui.set_context_submenu_title(SharedString::from(
        state.context_menu.submenu_title.as_str(),
    ));
    ui.set_context_submenu_items(to_slint_menu_model(&state.context_menu.submenu_items));
}

fn sync_agent_ui(ui: &MainWindow, agent: &AgentController, fm: &FileManagerState) {
    ui.set_agent_chat_open(agent.chat_open);
    ui.set_agent_router_tab(SharedString::from(agent.router_tab.as_str()));
    ui.set_agent_active_session_title(SharedString::from(agent.active_session_title()));

    let workspace_label = fm
        .current_dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| fm.current_dir.display().to_string());
    ui.set_agent_workspace_label(SharedString::from(workspace_label));
    ui.set_agent_has_attachment(agent.attached_path.is_some());
    ui.set_agent_attached_label(SharedString::from(agent.attached_label()));
    ui.set_agent_notice_message(SharedString::from(agent.notice_message.as_str()));

    let sessions: Vec<AgentSessionItem> = agent
        .filtered_sessions()
        .into_iter()
        .map(|s| AgentSessionItem {
            id: SharedString::from(s.id.as_str()),
            title: SharedString::from(s.title.as_str()),
            updated_display: SharedString::from(s.updated_display.as_str()),
            active: s.id == agent.active_session_id,
        })
        .collect();
    ui.set_agent_sessions(ModelRc::new(VecModel::from(sessions)));

    let messages: Vec<AgentMessageItem> = agent
        .active_session()
        .map(|s| {
            s.messages
                .iter()
                .map(|m| AgentMessageItem {
                    id: SharedString::from(m.id.as_str()),
                    is_user: m.role == MessageRole::User,
                    body: SharedString::from(m.body.as_str()),
                    checklist_text: SharedString::from(m.checklist_text.as_str()),
                    code_lang: SharedString::from(m.code_lang.as_str()),
                    code_snippet: SharedString::from(m.code_snippet.as_str()),
                    attachment_label: SharedString::from(m.attachment_label.as_str()),
                    timestamp_display: SharedString::from(m.timestamp_display.as_str()),
                })
                .collect()
        })
        .unwrap_or_default();
    ui.set_agent_messages(ModelRc::new(VecModel::from(messages)));

    let flows: Vec<AgentFlowEntry> = default_flow_presets()
        .into_iter()
        .map(|f| AgentFlowEntry {
            id: SharedString::from(f.id),
            title: SharedString::from(f.title),
            description: SharedString::from(f.description),
            prompt: SharedString::from(f.prompt),
        })
        .collect();
    ui.set_agent_flows(ModelRc::new(VecModel::from(flows)));

    let profiles: Vec<AgentProfileEntry> = build_agent_profiles(&fm.current_dir)
        .into_iter()
        .map(|p| AgentProfileEntry {
            id: SharedString::from(p.id),
            name: SharedString::from(p.name),
            status: SharedString::from(p.status),
            detail: SharedString::from(p.detail),
            active: p.active,
            available: p.available,
        })
        .collect();
    ui.set_agent_profiles(ModelRc::new(VecModel::from(profiles)));

    let tools: Vec<AgentToolEntry> = build_tool_statuses(&fm.caps)
        .into_iter()
        .map(|t| AgentToolEntry {
            name: SharedString::from(t.name),
            status: SharedString::from(t.status),
            available: t.available,
        })
        .collect();
    ui.set_agent_tool_statuses(ModelRc::new(VecModel::from(tools)));
}

fn copy_text_to_system_clipboard(text: &str, caps: &ToolCapabilities) -> String {
    if let Some(tool) = &caps.system_clipboard_tool {
        let mut cmd = Command::new(tool);
        if tool == "xclip" {
            cmd.args(["-selection", "clipboard"]);
        } else if tool == "xsel" {
            cmd.args(["--clipboard", "--input"]);
        }
        if let Ok(mut child) = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                use std::io::Write;
                let _ = stdin.write_all(text.as_bytes());
            }
            if child.wait().map(|s| s.success()).unwrap_or(false) {
                return format!("Copied code snippet to system clipboard ({})", tool);
            }
        }
    }
    "Clipboard tool (wl-copy/xclip/xsel) not found in PATH — snippet not copied to system clipboard."
        .to_string()
}

fn sync_sidebar_ui(ui: &MainWindow, state: &FileManagerState) {
    let place_items: Vec<PlaceItem> = state
        .places
        .iter()
        .map(|p| PlaceItem {
            id: SharedString::from(p.id.as_str()),
            label: SharedString::from(p.label.as_str()),
            path: SharedString::from(p.path.to_string_lossy().as_ref()),
            exists: p.exists,
            icon_kind: SharedString::from(p.icon_kind.as_str()),
        })
        .collect();
    ui.set_places(ModelRc::new(VecModel::from(place_items)));

    let storage_items: Vec<StorageItem> = state
        .storage
        .iter()
        .map(|v| StorageItem {
            name: SharedString::from(v.name.as_str()),
            mount_point: SharedString::from(v.mount_point.to_string_lossy().as_ref()),
            usage_display: SharedString::from(v.usage_display.as_str()),
            used_ratio: v.used_ratio,
        })
        .collect();
    ui.set_storage_volumes(ModelRc::new(VecModel::from(storage_items)));

    let fav_items: Vec<FavoriteItem> = state
        .favorites
        .iter()
        .map(|f| FavoriteItem {
            label: SharedString::from(f.label.as_str()),
            path: SharedString::from(f.path.to_string_lossy().as_ref()),
            exists: f.exists,
        })
        .collect();
    ui.set_favorites(ModelRc::new(VecModel::from(fav_items)));

    let tag_summaries = summarize_tags(&state.tag_map);
    let tag_items: Vec<TagItem> = tag_summaries
        .iter()
        .map(|t| TagItem {
            name: SharedString::from(t.name.as_str()),
            dot_color: parse_hex_color(&t.color_hex),
            count: t.count as i32,
            active: state
                .active_tag_filter
                .as_deref()
                .map(|a| a.eq_ignore_ascii_case(&t.name))
                .unwrap_or(false),
        })
        .collect();
    ui.set_tags(ModelRc::new(VecModel::from(tag_items)));
}

fn sync_selection_and_preview_ui(ui: &MainWindow, state: &FileManagerState) {
    let mut all_models = Vec::with_capacity(state.entries.len());
    let mut dir_models = Vec::new();
    let mut file_models = Vec::new();

    for (idx, entry) in state.entries.iter().enumerate() {
        let is_selected = state.selected_paths.contains(&entry.full_path);
        let slint_entry = to_slint_file_entry(idx, entry, is_selected);
        if entry.is_dir {
            dir_models.push(slint_entry.clone());
        } else {
            file_models.push(slint_entry.clone());
        }
        all_models.push(slint_entry);
    }

    ui.set_all_file_entries(ModelRc::new(VecModel::from(all_models)));
    ui.set_dir_file_entries(ModelRc::new(VecModel::from(dir_models)));
    ui.set_regular_file_entries(ModelRc::new(VecModel::from(file_models)));
    ui.set_selected_file_count(state.selected_paths.len() as i32);

    let preview = build_preview_info(
        &state.current_dir,
        &state.entries,
        &state.selected_paths,
        &state.tag_map,
        &state.caps,
    );

    let (has_image, preview_image) = match &preview.image_path {
        Some(path) => match Image::load_from_path(path) {
            Ok(img) => (true, img),
            Err(_) => (false, Image::default()),
        },
        None => (false, Image::default()),
    };

    ui.set_file_preview(PreviewData {
        title: SharedString::from(preview.title),
        type_label: SharedString::from(preview.type_label),
        size_display: SharedString::from(preview.size_display),
        modified_display: SharedString::from(preview.modified_display),
        path_display: SharedString::from(preview.path_display),
        symlink_display: SharedString::from(preview.symlink_display),
        tags_display: SharedString::from(preview.tags_display),
        preview_kind: SharedString::from(preview.preview_kind),
        text_snippet: SharedString::from(preview.text_snippet),
        has_image,
        preview_image,
        can_open_in_editor: preview.can_open_in_editor,
        editor_reason: SharedString::from(preview.editor_reason),
        can_run_preview: preview.can_run_preview,
        preview_reason: SharedString::from(preview.preview_reason),
        share_reason: SharedString::from(preview.share_reason),
    });

    match &state.clipboard {
        Some(cb) => {
            let mode = match cb.mode {
                ClipboardMode::Copy => "Internal clipboard (Copy)",
                ClipboardMode::Cut => "Internal clipboard (Cut)",
            };
            ui.set_has_clipboard(true);
            ui.set_clipboard_status(SharedString::from(format!(
                "{}: {} item(s)",
                mode,
                cb.source_paths.len()
            )));
        }
        None => {
            ui.set_has_clipboard(false);
            ui.set_clipboard_status(SharedString::default());
        }
    }
}

fn reload_directory(ui: &MainWindow, state: &mut FileManagerState, target_dir: PathBuf) {
    ui.set_fm_loading(true);
    state.favorites = load_favorites(&state.config_root);
    state.tag_map = load_tags(&state.config_root);

    match list_directory_filtered(
        &target_dir,
        &state.folder_search,
        state.show_hidden,
        state.sort_field,
        state.sort_asc,
        state.active_tag_filter.as_deref(),
        &state.tag_map,
    ) {
        Ok((canonical, entries)) => {
            let dir_changed = canonical != state.current_dir;
            state.current_dir = canonical.clone();
            state.entries = entries;
            if dir_changed {
                state.selected_paths.clear();
                state.anchor_index = None;
            } else {
                state
                    .selected_paths
                    .retain(|p| state.entries.iter().any(|e| &e.full_path == p));
            }

            let folder_name = canonical
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "/".to_string());
            ui.set_current_dir(SharedString::from(canonical.to_string_lossy().as_ref()));
            ui.set_current_folder_name(SharedString::from(folder_name.as_str()));
            ui.set_agent_workspace_label(SharedString::from(folder_name));

            let crumbs: Vec<BreadcrumbItem> = build_breadcrumbs(&canonical)
                .into_iter()
                .map(|b| BreadcrumbItem {
                    label: SharedString::from(b.label),
                    path: SharedString::from(b.path.to_string_lossy().as_ref()),
                })
                .collect();
            ui.set_breadcrumbs(ModelRc::new(VecModel::from(crumbs)));
            ui.set_view_mode(SharedString::from(state.view_mode.as_str()));
            ui.set_show_hidden(state.show_hidden);
            ui.set_active_tag_filter(SharedString::from(
                state.active_tag_filter.as_deref().unwrap_or(""),
            ));
            ui.set_terminal_available(state.caps.preferred_terminal.is_some());
            ui.set_file_error_message(SharedString::default());
        }
        Err(err) => {
            ui.set_file_error_message(SharedString::from(err));
        }
    }

    sync_sidebar_ui(ui, state);
    sync_selection_and_preview_ui(ui, state);
    ui.set_fm_loading(false);
}

fn open_item_menu_at(ui: &MainWindow, state: &mut FileManagerState, x: f32, y: f32) {
    let selected_entries: Vec<&FsEntry> = state
        .entries
        .iter()
        .filter(|e| state.selected_paths.contains(&e.full_path))
        .collect();

    let is_fav = selected_entries.len() == 1
        && state
            .favorites
            .iter()
            .any(|f| f.path == selected_entries[0].full_path);

    let items = build_item_context_menu(
        &selected_entries,
        state.clipboard.is_some(),
        is_fav,
        &state.caps,
    );
    let first_enabled = items.iter().position(|m| m.enabled).unwrap_or(0);

    state.context_menu = MenuContextState {
        open: true,
        kind: ContextMenuKind::Item,
        items,
        active_index: first_enabled,
        submenu_open: false,
        submenu_title: String::new(),
        submenu_items: Vec::new(),
    };
    ui.set_context_menu_x(x);
    ui.set_context_menu_y(y);
    sync_context_menu_ui(ui, state);
}

fn open_empty_menu_at(ui: &MainWindow, state: &mut FileManagerState, x: f32, y: f32) {
    let items = build_empty_area_context_menu(
        state.clipboard.is_some(),
        state.sort_field,
        state.view_mode,
        state.show_hidden,
        &state.caps,
    );
    let first_enabled = items.iter().position(|m| m.enabled).unwrap_or(0);

    state.context_menu = MenuContextState {
        open: true,
        kind: ContextMenuKind::EmptyArea,
        items,
        active_index: first_enabled,
        submenu_open: false,
        submenu_title: String::new(),
        submenu_items: Vec::new(),
    };
    ui.set_context_menu_x(x);
    ui.set_context_menu_y(y);
    sync_context_menu_ui(ui, state);
}

fn close_context_menu(ui: &MainWindow, state: &mut FileManagerState) {
    state.context_menu.open = false;
    state.context_menu.submenu_open = false;
    sync_context_menu_ui(ui, state);
}

fn trigger_paste(ui: &MainWindow, state: &mut FileManagerState, policy: ConflictPolicy) {
    let Some(clipboard) = state.clipboard.clone() else {
        ui.set_file_error_message(SharedString::from("Internal clipboard is empty."));
        return;
    };
    let target_dir = state.current_dir.clone();
    match paste_entries(&clipboard, &target_dir, policy) {
        Ok(PasteOutcome::Conflict { conflicting_names }) => {
            ui.set_conflict_summary(SharedString::from(conflicting_names.join(", ")));
            ui.set_conflict_dialog_open(true);
        }
        Ok(PasteOutcome::Completed(paths)) => {
            ui.set_conflict_dialog_open(false);
            if clipboard.mode == ClipboardMode::Cut {
                state.clipboard = None;
            }
            ui.set_file_error_message(SharedString::default());
            ui.set_file_info_message(SharedString::from(format!(
                "Pasted {} item(s)",
                paths.len()
            )));
            reload_directory(ui, state, target_dir);
        }
        Err(err) => {
            ui.set_conflict_dialog_open(false);
            ui.set_file_error_message(SharedString::from(err));
        }
    }
}

fn request_permanent_delete_for_selection(ui: &MainWindow, state: &mut FileManagerState) {
    let targets: Vec<(String, PathBuf)> = state
        .entries
        .iter()
        .filter(|e| state.selected_paths.contains(&e.full_path))
        .map(|e| (e.name.clone(), e.full_path.clone()))
        .collect();

    if targets.is_empty() {
        return;
    }

    state.pending_delete.request(targets);
    ui.set_delete_target_name(SharedString::from(state.pending_delete.summary_label()));
    ui.set_delete_confirm_open(true);
}

fn request_trash_for_selection(ui: &MainWindow, state: &mut FileManagerState) {
    if state.selected_paths.is_empty() {
        return;
    }
    match move_to_trash(&state.selected_paths, &state.caps) {
        Ok(n) => {
            ui.set_file_error_message(SharedString::default());
            ui.set_file_info_message(SharedString::from(format!(
                "Moved {} item(s) to Trash via gio",
                n
            )));
            let dir = state.current_dir.clone();
            reload_directory(ui, state, dir);
        }
        Err(err) => {
            ui.set_file_error_message(SharedString::from(err));
        }
    }
}

fn open_rename_for_selection(ui: &MainWindow, state: &mut FileManagerState) {
    if state.selected_paths.len() != 1 {
        return;
    }
    let Some(entry) = state
        .entries
        .iter()
        .find(|e| e.full_path == state.selected_paths[0])
    else {
        return;
    };
    state.pending_rename_target = Some(entry.full_path.clone());
    ui.set_rename_name_input(SharedString::from(entry.name.as_str()));
    ui.set_rename_dialog_open(true);
}

fn execute_context_action(ui: &MainWindow, state: &mut FileManagerState, action_id: &str) {
    match action_id {
        "submenu_open_with" => {
            state.context_menu.submenu_open = true;
            state.context_menu.submenu_title = "Open With".to_string();
            state.context_menu.submenu_items = build_open_with_submenu(&state.caps);
            sync_context_menu_ui(ui, state);
            return;
        }
        "submenu_tags" => {
            state.context_menu.submenu_open = true;
            state.context_menu.submenu_title = "Tags".to_string();
            state.context_menu.submenu_items =
                build_tags_submenu(&state.selected_paths, &state.tag_map);
            sync_context_menu_ui(ui, state);
            return;
        }
        _ => {}
    }

    close_context_menu(ui, state);

    if let Some(program) = action_id.strip_prefix("open_with:") {
        if let Some(path) = state.selected_paths.first() {
            match open_with_program(path, program) {
                Ok(msg) => ui.set_file_info_message(SharedString::from(msg)),
                Err(err) => ui.set_file_error_message(SharedString::from(err)),
            }
        }
        return;
    }

    if let Some(payload) = action_id.strip_prefix("tag_toggle:") {
        if let Some((tag, color)) = payload.split_once('|') {
            match toggle_tag(&state.config_root, &state.selected_paths, tag, color) {
                Ok(()) => {
                    ui.set_file_info_message(SharedString::from(format!("Updated tag {}", tag)));
                    let dir = state.current_dir.clone();
                    reload_directory(ui, state, dir);
                }
                Err(err) => ui.set_file_error_message(SharedString::from(err)),
            }
        }
        return;
    }

    match action_id {
        "tag_clear" => match clear_tags(&state.config_root, &state.selected_paths) {
            Ok(()) => {
                ui.set_file_info_message(SharedString::from("Cleared tags on selection"));
                let dir = state.current_dir.clone();
                reload_directory(ui, state, dir);
            }
            Err(err) => ui.set_file_error_message(SharedString::from(err)),
        },
        "open" | "open_folder" => {
            if let Some(path) = state.selected_paths.first().cloned() {
                if let Some(entry) = state.entries.iter().find(|e| e.full_path == path).cloned() {
                    if entry.is_dir {
                        reload_directory(ui, state, entry.full_path);
                    } else {
                        match open_with_default_app(&entry.full_path, &state.caps) {
                            Ok(msg) => ui.set_file_info_message(SharedString::from(msg)),
                            Err(err) => ui.set_file_error_message(SharedString::from(err)),
                        }
                    }
                }
            }
        }
        "open_in_editor" => {
            if let Some(path) = state.selected_paths.first() {
                if let Some((_, bin)) = &state.caps.preferred_editor {
                    match open_with_program(path, bin) {
                        Ok(msg) => ui.set_file_info_message(SharedString::from(msg)),
                        Err(err) => ui.set_file_error_message(SharedString::from(err)),
                    }
                } else {
                    ui.set_file_error_message(SharedString::from(
                        "No supported editor found in PATH.",
                    ));
                }
            }
        }
        "cut" => {
            if !state.selected_paths.is_empty() {
                state.clipboard = Some(ClipboardPayload {
                    source_paths: state.selected_paths.clone(),
                    mode: ClipboardMode::Cut,
                });
                ui.set_file_info_message(SharedString::from(format!(
                    "Cut {} item(s) to internal clipboard",
                    state.selected_paths.len()
                )));
                sync_selection_and_preview_ui(ui, state);
            }
        }
        "copy" => {
            if !state.selected_paths.is_empty() {
                state.clipboard = Some(ClipboardPayload {
                    source_paths: state.selected_paths.clone(),
                    mode: ClipboardMode::Copy,
                });
                ui.set_file_info_message(SharedString::from(format!(
                    "Copied {} item(s) to internal clipboard",
                    state.selected_paths.len()
                )));
                sync_selection_and_preview_ui(ui, state);
            }
        }
        "paste" => trigger_paste(ui, state, ConflictPolicy::Ask),
        "duplicate" => match duplicate_entries(&state.selected_paths) {
            Ok(created) => {
                ui.set_file_info_message(SharedString::from(format!(
                    "Duplicated {} item(s)",
                    created.len()
                )));
                let dir = state.current_dir.clone();
                reload_directory(ui, state, dir);
            }
            Err(err) => ui.set_file_error_message(SharedString::from(err)),
        },
        "rename" => open_rename_for_selection(ui, state),
        "create_link" => {
            if let Some(path) = state.selected_paths.first() {
                match create_symlink_for(path) {
                    Ok(link) => {
                        ui.set_file_info_message(SharedString::from(format!(
                            "Created symlink '{}'",
                            link.file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_default()
                        )));
                        let dir = state.current_dir.clone();
                        reload_directory(ui, state, dir);
                    }
                    Err(err) => ui.set_file_error_message(SharedString::from(err)),
                }
            }
        }
        "copy_path" => {
            if let Some(path) = state.selected_paths.first() {
                match copy_path_to_clipboard(path, &state.caps) {
                    Ok(msg) => ui.set_file_info_message(SharedString::from(msg)),
                    Err(err) => ui.set_file_error_message(SharedString::from(err)),
                }
            }
        }
        "move_to_trash" => request_trash_for_selection(ui, state),
        "delete_permanently" => request_permanent_delete_for_selection(ui, state),
        "compress" => {
            let dir = state.current_dir.clone();
            match compress_entries_tar_gz(&state.selected_paths, &dir, &state.caps) {
                Ok(archive) => {
                    ui.set_file_info_message(SharedString::from(format!(
                        "Created archive '{}'",
                        archive
                            .file_name()
                            .map(|n| n.to_string_lossy().to_string())
                            .unwrap_or_default()
                    )));
                    reload_directory(ui, state, dir);
                }
                Err(err) => ui.set_file_error_message(SharedString::from(err)),
            }
        }
        "extract_here" => {
            if let Some(path) = state.selected_paths.first().cloned() {
                let dir = state.current_dir.clone();
                match extract_archive_here(&path, &dir, &state.caps) {
                    Ok(out_dir) => {
                        ui.set_file_info_message(SharedString::from(format!(
                            "Extracted to '{}'",
                            out_dir
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_default()
                        )));
                        reload_directory(ui, state, dir);
                    }
                    Err(err) => ui.set_file_error_message(SharedString::from(err)),
                }
            }
        }
        "toggle_favorite" => {
            if let Some(path) = state.selected_paths.first().cloned() {
                match toggle_favorite(&state.config_root, &path) {
                    Ok(added) => {
                        ui.set_file_info_message(SharedString::from(if added {
                            "Added to Favorites"
                        } else {
                            "Removed from Favorites"
                        }));
                        let dir = state.current_dir.clone();
                        reload_directory(ui, state, dir);
                    }
                    Err(err) => ui.set_file_error_message(SharedString::from(err)),
                }
            }
        }
        "properties" | "folder_properties" => {
            ui.set_properties_dialog_open(true);
        }
        "new_folder" => {
            ui.set_new_folder_name_input(SharedString::from("New Folder"));
            ui.set_new_folder_dialog_open(true);
        }
        "select_all" => {
            state.selected_paths = state.entries.iter().map(|e| e.full_path.clone()).collect();
            sync_selection_and_preview_ui(ui, state);
        }
        "refresh" => {
            let dir = state.current_dir.clone();
            reload_directory(ui, state, dir);
        }
        "sort_name" | "sort_type" | "sort_size" | "sort_modified" => {
            let next_field = SortField::from_str(action_id.trim_start_matches("sort_"));
            if state.sort_field == next_field {
                state.sort_asc = !state.sort_asc;
            } else {
                state.sort_field = next_field;
                state.sort_asc = true;
            }
            let dir = state.current_dir.clone();
            reload_directory(ui, state, dir);
        }
        "view_grid" | "view_list" | "view_spatial" => {
            state.view_mode = ViewMode::from_str(action_id.trim_start_matches("view_"));
            ui.set_view_mode(SharedString::from(state.view_mode.as_str()));
        }
        "toggle_hidden" => {
            state.show_hidden = !state.show_hidden;
            let dir = state.current_dir.clone();
            reload_directory(ui, state, dir);
        }
        "open_terminal" => match open_terminal_in_dir(&state.current_dir, &state.caps) {
            Ok(msg) => ui.set_file_info_message(SharedString::from(msg)),
            Err(err) => ui.set_file_error_message(SharedString::from(err)),
        },
        _ => {}
    }
}

fn main() -> Result<(), slint::PlatformError> {
    let ui = MainWindow::new()?;

    let catalog = load_application_catalog();
    let launcher_state = Rc::new(RefCell::new(LauncherState {
        filtered: catalog.clone(),
        catalog,
        query: String::new(),
        category: "All Apps".to_string(),
    }));

    let cfg = config_dir();
    let initial_dir = home_directory();
    let agent_state = Rc::new(RefCell::new(AgentController::load(cfg.clone())));
    let fm_state = Rc::new(RefCell::new(FileManagerState {
        caps: ToolCapabilities::detect(),
        places: default_places(),
        storage: read_local_storage(),
        favorites: load_favorites(&cfg),
        tag_map: load_tags(&cfg),
        config_root: cfg,
        current_dir: initial_dir.clone(),
        entries: Vec::new(),
        selected_paths: Vec::new(),
        anchor_index: None,
        folder_search: String::new(),
        view_mode: ViewMode::Grid,
        sort_field: SortField::Name,
        sort_asc: true,
        show_hidden: false,
        active_tag_filter: None,
        clipboard: None,
        pending_delete: PendingDeleteState::default(),
        pending_rename_target: None,
        context_menu: MenuContextState::default(),
    }));

    sync_running_apps(&ui);
    sync_launcher_ui(&ui, &mut launcher_state.borrow_mut());
    reload_directory(&ui, &mut fm_state.borrow_mut(), initial_dir);
    sync_agent_ui(&ui, &agent_state.borrow(), &fm_state.borrow());

    {
        let ui_weak = ui.as_weak();
        ui.on_power_action_requested(move |action| {
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_pending_power_action(action);
                ui.set_power_error_message(SharedString::default());
                ui.set_power_menu_open(false);
                ui.set_power_confirm_open(true);
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        ui.on_power_action_confirmed(move |action| {
            if let Some(ui) = ui_weak.upgrade() {
                if let Err(err) = request_power_action(action.as_str()) {
                    ui.set_power_error_message(SharedString::from(err));
                }
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        ui.on_set_system_volume(move |percent| {
            let result = set_system_volume(percent.round() as i32);
            if let Some(ui) = ui_weak.upgrade() {
                sync_volume_status(&ui);
                if let Err(error) = result {
                    set_volume_control_error(&ui, error);
                }
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        ui.on_toggle_system_mute(move || {
            let result = toggle_system_mute();
            if let Some(ui) = ui_weak.upgrade() {
                sync_volume_status(&ui);
                if let Err(error) = result {
                    set_volume_control_error(&ui, error);
                }
            }
        });
    }

    let status_refreshing = Arc::new(AtomicBool::new(false));
    refresh_system_status_async(ui.as_weak(), Arc::clone(&status_refreshing));

    let status_timer = Timer::default();
    {
        let ui_weak = ui.as_weak();
        let refreshing = Arc::clone(&status_refreshing);
        status_timer.start(TimerMode::Repeated, Duration::from_secs(15), move || {
            refresh_system_status_async(ui_weak.clone(), Arc::clone(&refreshing));
        });
    }

    let running_apps_timer = Timer::default();
    {
        let ui_weak = ui.as_weak();
        running_apps_timer.start(TimerMode::Repeated, Duration::from_secs(1), move || {
            if let Some(ui) = ui_weak.upgrade() {
                sync_running_apps(&ui);
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        ui.on_focus_running_app(move |window_id| {
            if let Err(error) = focus_running_window(window_id.as_str()) {
                if let Some(ui) = ui_weak.upgrade() {
                    ui.set_launcher_status_is_error(true);
                    ui.set_launcher_status_message(SharedString::from(error));
                }
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        ui.on_close_running_app(move |window_id| {
            if let Err(error) = close_running_window(window_id.as_str()) {
                if let Some(ui) = ui_weak.upgrade() {
                    ui.set_launcher_status_is_error(true);
                    ui.set_launcher_status_message(SharedString::from(error));
                }
            }
        });
    }

    // --- Preserved Launcher Callbacks ---
    {
        let ui_weak = ui.as_weak();
        let state = Rc::clone(&launcher_state);
        ui.on_search_changed(move |query| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut s = state.borrow_mut();
                s.query = query.to_string();
                ui.set_launcher_status_message(SharedString::default());
                ui.set_launcher_status_is_error(false);
                sync_launcher_ui(&ui, &mut s);
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let state = Rc::clone(&launcher_state);
        ui.on_category_selected(move |category| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut s = state.borrow_mut();
                s.category = category.to_string();
                ui.set_active_category(category);
                ui.set_launcher_status_message(SharedString::default());
                ui.set_launcher_status_is_error(false);
                sync_launcher_ui(&ui, &mut s);
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let state = Rc::clone(&launcher_state);
        let fm = Rc::clone(&fm_state);
        ui.on_launch_app(move |index| {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let selected = {
                let s = state.borrow();
                (index >= 0)
                    .then(|| s.filtered.get(index as usize).cloned())
                    .flatten()
            };

            let Some(app) = selected else {
                ui.set_launcher_status_is_error(true);
                ui.set_launcher_status_message(SharedString::from(
                    "No matching application selected.",
                ));
                return;
            };

            match launch_application(&app) {
                Ok(LaunchOutcome::OpenFileBrowser) => {
                    ui.set_launcher_status_message(SharedString::default());
                    ui.set_launcher_status_is_error(false);
                    ui.set_file_browser_open(true);
                    let mut fs = fm.borrow_mut();
                    let dir = fs.current_dir.clone();
                    reload_directory(&ui, &mut fs, dir);
                }
                Ok(LaunchOutcome::Spawned(name)) => {
                    ui.set_launcher_status_is_error(false);
                    ui.set_launcher_status_message(SharedString::from(format!(
                        "Launched {}",
                        name
                    )));
                }
                Err(err) => {
                    ui.set_launcher_status_is_error(true);
                    ui.set_launcher_status_message(SharedString::from(err));
                }
            }
        });
    }

    // --- File Manager Navigation & Filtering ---
    {
        let ui_weak = ui.as_weak();
        let fm = Rc::clone(&fm_state);
        ui.on_file_navigate_path(move |raw_path| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut fs = fm.borrow_mut();
                close_context_menu(&ui, &mut fs);
                fs.active_tag_filter = None;
                let path = PathBuf::from(raw_path.as_str());
                if path.is_dir() {
                    reload_directory(&ui, &mut fs, path);
                } else if let Some(parent) = path.parent() {
                    reload_directory(&ui, &mut fs, parent.to_path_buf());
                }
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let fm = Rc::clone(&fm_state);
        ui.on_file_navigate_up(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut fs = fm.borrow_mut();
                close_context_menu(&ui, &mut fs);
                if let Some(parent) = fs.current_dir.parent().map(Path::to_path_buf) {
                    reload_directory(&ui, &mut fs, parent);
                }
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let fm = Rc::clone(&fm_state);
        ui.on_file_refresh(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut fs = fm.borrow_mut();
                fs.places = default_places();
                fs.storage = read_local_storage();
                let dir = fs.current_dir.clone();
                reload_directory(&ui, &mut fs, dir);
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let fm = Rc::clone(&fm_state);
        ui.on_file_search_changed(move |q| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut fs = fm.borrow_mut();
                fs.folder_search = q.to_string();
                let dir = fs.current_dir.clone();
                reload_directory(&ui, &mut fs, dir);
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let fm = Rc::clone(&fm_state);
        ui.on_file_set_view_mode(move |mode| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut fs = fm.borrow_mut();
                fs.view_mode = ViewMode::from_str(mode.as_str());
                ui.set_view_mode(SharedString::from(fs.view_mode.as_str()));
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let fm = Rc::clone(&fm_state);
        ui.on_file_toggle_tag_filter(move |tag| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut fs = fm.borrow_mut();
                let tag_s = tag.to_string();
                if fs.active_tag_filter.as_deref() == Some(tag_s.as_str()) {
                    fs.active_tag_filter = None;
                } else {
                    fs.active_tag_filter = Some(tag_s);
                }
                let dir = fs.current_dir.clone();
                reload_directory(&ui, &mut fs, dir);
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let fm = Rc::clone(&fm_state);
        ui.on_file_clear_filters(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut fs = fm.borrow_mut();
                fs.active_tag_filter = None;
                fs.folder_search.clear();
                ui.set_folder_search_query(SharedString::default());
                let dir = fs.current_dir.clone();
                reload_directory(&ui, &mut fs, dir);
            }
        });
    }

    // --- Selection, Activation, Right-Click & Keyboard Context Menu ---
    {
        let ui_weak = ui.as_weak();
        let fm = Rc::clone(&fm_state);
        ui.on_file_item_clicked(move |idx, ctrl, shift| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut fs = fm.borrow_mut();
                close_context_menu(&ui, &mut fs);
                if idx >= 0 {
                    let entries = fs.entries.clone();
                    let mut selected = std::mem::take(&mut fs.selected_paths);
                    let mut anchor = fs.anchor_index;
                    apply_item_click(
                        &entries,
                        &mut selected,
                        &mut anchor,
                        idx as usize,
                        ctrl,
                        shift,
                    );
                    fs.selected_paths = selected;
                    fs.anchor_index = anchor;
                    sync_selection_and_preview_ui(&ui, &fs);
                }
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let fm = Rc::clone(&fm_state);
        ui.on_file_item_activated(move |idx| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut fs = fm.borrow_mut();
                close_context_menu(&ui, &mut fs);
                if let Some(entry) = (idx >= 0)
                    .then(|| fs.entries.get(idx as usize).cloned())
                    .flatten()
                {
                    if entry.is_dir {
                        reload_directory(&ui, &mut fs, entry.full_path);
                    } else {
                        match open_with_default_app(&entry.full_path, &fs.caps) {
                            Ok(msg) => ui.set_file_info_message(SharedString::from(msg)),
                            Err(err) => ui.set_file_error_message(SharedString::from(err)),
                        }
                    }
                }
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let fm = Rc::clone(&fm_state);
        ui.on_file_item_right_clicked(move |idx, x, y| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut fs = fm.borrow_mut();
                if idx >= 0 {
                    let entries = fs.entries.clone();
                    let mut selected = std::mem::take(&mut fs.selected_paths);
                    let mut anchor = fs.anchor_index;
                    apply_right_click_selection(&entries, &mut selected, &mut anchor, idx as usize);
                    fs.selected_paths = selected;
                    fs.anchor_index = anchor;
                    sync_selection_and_preview_ui(&ui, &fs);
                    open_item_menu_at(&ui, &mut fs, x, y);
                }
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let fm = Rc::clone(&fm_state);
        ui.on_file_empty_right_clicked(move |x, y| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut fs = fm.borrow_mut();
                open_empty_menu_at(&ui, &mut fs, x, y);
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let fm = Rc::clone(&fm_state);
        ui.on_file_open_context_menu_keyboard(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut fs = fm.borrow_mut();
                if fs.selected_paths.is_empty() {
                    open_empty_menu_at(&ui, &mut fs, 260.0, 140.0);
                } else {
                    open_item_menu_at(&ui, &mut fs, 280.0, 160.0);
                }
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let fm = Rc::clone(&fm_state);
        ui.on_file_context_menu_action(move |action_id| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut fs = fm.borrow_mut();
                execute_context_action(&ui, &mut fs, action_id.as_str());
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let fm = Rc::clone(&fm_state);
        ui.on_file_context_menu_move(move |delta| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut fs = fm.borrow_mut();
                let next =
                    next_enabled_index(&fs.context_menu.items, fs.context_menu.active_index, delta);
                fs.context_menu.active_index = next;
                ui.set_context_menu_active_index(next as i32);
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let fm = Rc::clone(&fm_state);
        ui.on_file_close_context_menu(move || {
            if let Some(ui) = ui_weak.upgrade() {
                close_context_menu(&ui, &mut fm.borrow_mut());
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let fm = Rc::clone(&fm_state);
        ui.on_file_close_context_submenu(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut fs = fm.borrow_mut();
                fs.context_menu.submenu_open = false;
                sync_context_menu_ui(&ui, &fs);
            }
        });
    }

    // --- Modals & File Operations ---
    {
        let ui_weak = ui.as_weak();
        ui.on_file_open_new_folder_dialog(move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_new_folder_name_input(SharedString::from("New Folder"));
                ui.set_new_folder_dialog_open(true);
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let fm = Rc::clone(&fm_state);
        ui.on_file_submit_new_folder(move |name| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut fs = fm.borrow_mut();
                let dir = fs.current_dir.clone();
                match create_new_folder(&dir, name.as_str()) {
                    Ok(_) => {
                        ui.set_new_folder_dialog_open(false);
                        ui.set_file_info_message(SharedString::from(format!(
                            "Created folder '{}'",
                            name
                        )));
                        reload_directory(&ui, &mut fs, dir);
                    }
                    Err(err) => {
                        ui.set_file_error_message(SharedString::from(err));
                    }
                }
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        ui.on_file_cancel_new_folder(move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_new_folder_dialog_open(false);
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let fm = Rc::clone(&fm_state);
        ui.on_file_open_rename_dialog(move || {
            if let Some(ui) = ui_weak.upgrade() {
                open_rename_for_selection(&ui, &mut fm.borrow_mut());
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let fm = Rc::clone(&fm_state);
        ui.on_file_submit_rename(move |new_name| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut fs = fm.borrow_mut();
                let Some(target) = fs.pending_rename_target.clone() else {
                    ui.set_rename_dialog_open(false);
                    return;
                };
                match rename_entry(&target, new_name.as_str()) {
                    Ok(renamed) => {
                        fs.pending_rename_target = None;
                        fs.selected_paths = vec![renamed];
                        ui.set_rename_dialog_open(false);
                        ui.set_file_info_message(SharedString::from(format!(
                            "Renamed to '{}'",
                            new_name
                        )));
                        let dir = fs.current_dir.clone();
                        reload_directory(&ui, &mut fs, dir);
                    }
                    Err(err) => {
                        ui.set_file_error_message(SharedString::from(err));
                    }
                }
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let fm = Rc::clone(&fm_state);
        ui.on_file_cancel_rename(move || {
            if let Some(ui) = ui_weak.upgrade() {
                fm.borrow_mut().pending_rename_target = None;
                ui.set_rename_dialog_open(false);
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let fm = Rc::clone(&fm_state);
        ui.on_file_request_trash(move || {
            if let Some(ui) = ui_weak.upgrade() {
                request_trash_for_selection(&ui, &mut fm.borrow_mut());
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let fm = Rc::clone(&fm_state);
        ui.on_file_request_delete_permanent(move || {
            if let Some(ui) = ui_weak.upgrade() {
                request_permanent_delete_for_selection(&ui, &mut fm.borrow_mut());
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let fm = Rc::clone(&fm_state);
        ui.on_file_confirm_delete(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut fs = fm.borrow_mut();
                let deleted_paths = fs.pending_delete.target_paths();
                ui.set_delete_confirm_open(false);
                ui.set_delete_target_name(SharedString::default());
                match fs.pending_delete.confirm() {
                    Ok(n) => {
                        if let Some(cb) = &mut fs.clipboard {
                            cb.source_paths.retain(|p| !deleted_paths.contains(p));
                            if cb.source_paths.is_empty() {
                                fs.clipboard = None;
                            }
                        }
                        ui.set_file_error_message(SharedString::default());
                        ui.set_file_info_message(SharedString::from(format!(
                            "Permanently deleted {} item(s)",
                            n
                        )));
                        let dir = fs.current_dir.clone();
                        reload_directory(&ui, &mut fs, dir);
                    }
                    Err(err) => {
                        ui.set_file_error_message(SharedString::from(err));
                    }
                }
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let fm = Rc::clone(&fm_state);
        ui.on_file_cancel_delete(move || {
            if let Some(ui) = ui_weak.upgrade() {
                fm.borrow_mut().pending_delete.cancel();
                ui.set_delete_confirm_open(false);
                ui.set_delete_target_name(SharedString::default());
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let fm = Rc::clone(&fm_state);
        ui.on_file_resolve_paste_conflict(move |choice| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut fs = fm.borrow_mut();
                match choice.as_str() {
                    "keep_both" => trigger_paste(&ui, &mut fs, ConflictPolicy::KeepBoth),
                    "overwrite" => trigger_paste(&ui, &mut fs, ConflictPolicy::Overwrite),
                    _ => ui.set_conflict_dialog_open(false),
                }
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        ui.on_file_open_properties(move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_properties_dialog_open(true);
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        ui.on_file_close_properties(move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_properties_dialog_open(false);
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let fm = Rc::clone(&fm_state);
        ui.on_file_open_terminal(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let fs = fm.borrow();
                match open_terminal_in_dir(&fs.current_dir, &fs.caps) {
                    Ok(msg) => ui.set_file_info_message(SharedString::from(msg)),
                    Err(err) => ui.set_file_error_message(SharedString::from(err)),
                }
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let fm = Rc::clone(&fm_state);
        ui.on_file_open_in_editor(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut fs = fm.borrow_mut();
                execute_context_action(&ui, &mut fs, "open_in_editor");
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let fm = Rc::clone(&fm_state);
        ui.on_file_run_preview(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let fs = fm.borrow();
                if let Some(path) = fs.selected_paths.first() {
                    if let Some(entry) = fs.entries.iter().find(|e| &e.full_path == path) {
                        match run_safe_preview(entry, &fs.caps) {
                            Ok(msg) => ui.set_file_info_message(SharedString::from(msg)),
                            Err(err) => ui.set_file_error_message(SharedString::from(err)),
                        }
                    }
                }
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let fm = Rc::clone(&fm_state);
        ui.on_file_copy_selected(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut fs = fm.borrow_mut();
                execute_context_action(&ui, &mut fs, "copy");
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let fm = Rc::clone(&fm_state);
        ui.on_file_cut_selected(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut fs = fm.borrow_mut();
                execute_context_action(&ui, &mut fs, "cut");
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let fm = Rc::clone(&fm_state);
        ui.on_file_paste(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut fs = fm.borrow_mut();
                trigger_paste(&ui, &mut fs, ConflictPolicy::Ask);
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let fm = Rc::clone(&fm_state);
        ui.on_file_select_all(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut fs = fm.borrow_mut();
                execute_context_action(&ui, &mut fs, "select_all");
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let fm = Rc::clone(&fm_state);
        ui.on_file_toggle_hidden(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut fs = fm.borrow_mut();
                execute_context_action(&ui, &mut fs, "toggle_hidden");
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        ui.on_file_clear_error(move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_file_error_message(SharedString::default());
            }
        });
    }

    // --- Desktop Agent Callbacks (Collapsed Dock & Expanded Chat) ---
    {
        let ui_weak = ui.as_weak();
        let ag = Rc::clone(&agent_state);
        let fm = Rc::clone(&fm_state);
        ui.on_agent_toggle_chat(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut agent = ag.borrow_mut();
                let opened = agent.toggle_chat();
                if opened {
                    ui.set_file_browser_open(false);
                    ui.set_status_popover_open(false);
                }
                sync_agent_ui(&ui, &agent, &fm.borrow());
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let ag = Rc::clone(&agent_state);
        let fm = Rc::clone(&fm_state);
        ui.on_agent_close_chat(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut agent = ag.borrow_mut();
                agent.close_chat();
                sync_agent_ui(&ui, &agent, &fm.borrow());
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let ag = Rc::clone(&agent_state);
        let fm = Rc::clone(&fm_state);
        ui.on_agent_submit_prompt(move |raw_prompt| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut agent = ag.borrow_mut();
                let fm_ref = fm.borrow();
                match agent.submit_prompt(raw_prompt.as_str(), &fm_ref.current_dir, &fm_ref.caps) {
                    Ok(()) => {
                        ui.set_agent_prompt_text(SharedString::default());
                        ui.set_file_browser_open(false);
                        ui.set_status_popover_open(false);
                    }
                    Err(err) => {
                        agent.notice_message = err;
                    }
                }
                sync_agent_ui(&ui, &agent, &fm_ref);
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let ag = Rc::clone(&agent_state);
        let fm = Rc::clone(&fm_state);
        ui.on_agent_run_quick_prompt(move |prompt| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut agent = ag.borrow_mut();
                let fm_ref = fm.borrow();
                if let Err(err) =
                    agent.submit_prompt(prompt.as_str(), &fm_ref.current_dir, &fm_ref.caps)
                {
                    agent.notice_message = err;
                } else {
                    ui.set_agent_prompt_text(SharedString::default());
                    ui.set_file_browser_open(false);
                    ui.set_status_popover_open(false);
                }
                sync_agent_ui(&ui, &agent, &fm_ref);
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let ag = Rc::clone(&agent_state);
        let fm = Rc::clone(&fm_state);
        ui.on_agent_select_router_tab(move |tab| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut agent = ag.borrow_mut();
                agent.router_tab = RouterTab::from_str(tab.as_str());
                sync_agent_ui(&ui, &agent, &fm.borrow());
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let ag = Rc::clone(&agent_state);
        let fm = Rc::clone(&fm_state);
        ui.on_agent_new_chat(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut agent = ag.borrow_mut();
                agent.create_new_chat();
                ui.set_file_browser_open(false);
                sync_agent_ui(&ui, &agent, &fm.borrow());
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let ag = Rc::clone(&agent_state);
        let fm = Rc::clone(&fm_state);
        ui.on_agent_select_session(move |session_id| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut agent = ag.borrow_mut();
                agent.select_session(session_id.as_str());
                sync_agent_ui(&ui, &agent, &fm.borrow());
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let ag = Rc::clone(&agent_state);
        let fm = Rc::clone(&fm_state);
        ui.on_agent_delete_session(move |session_id| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut agent = ag.borrow_mut();
                agent.delete_session(session_id.as_str());
                sync_agent_ui(&ui, &agent, &fm.borrow());
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let ag = Rc::clone(&agent_state);
        let fm = Rc::clone(&fm_state);
        ui.on_agent_history_search_changed(move |query| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut agent = ag.borrow_mut();
                agent.history_query = query.to_string();
                sync_agent_ui(&ui, &agent, &fm.borrow());
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let ag = Rc::clone(&agent_state);
        let fm = Rc::clone(&fm_state);
        ui.on_agent_toggle_attach_context(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut agent = ag.borrow_mut();
                let fm_ref = fm.borrow();
                if agent.attached_path.is_some() {
                    agent.attach_path(None);
                } else {
                    let target = fm_ref
                        .selected_paths
                        .first()
                        .cloned()
                        .unwrap_or_else(|| fm_ref.current_dir.clone());
                    agent.attach_path(Some(target));
                }
                sync_agent_ui(&ui, &agent, &fm_ref);
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let ag = Rc::clone(&agent_state);
        let fm = Rc::clone(&fm_state);
        ui.on_agent_clear_attachment(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut agent = ag.borrow_mut();
                agent.attach_path(None);
                sync_agent_ui(&ui, &agent, &fm.borrow());
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let ag = Rc::clone(&agent_state);
        let fm = Rc::clone(&fm_state);
        ui.on_agent_copy_code(move |code| {
            if let Some(ui) = ui_weak.upgrade() {
                let mut agent = ag.borrow_mut();
                let fm_ref = fm.borrow();
                agent.notice_message = copy_text_to_system_clipboard(code.as_str(), &fm_ref.caps);
                sync_agent_ui(&ui, &agent, &fm_ref);
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        let ag = Rc::clone(&agent_state);
        let fm = Rc::clone(&fm_state);
        ui.on_agent_mic_clicked(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let mut agent = ag.borrow_mut();
                agent.open_chat();
                agent.notice_message =
                    "Voice input unavailable: microphone/STT backend belum tersambung.".to_string();
                sync_agent_ui(&ui, &agent, &fm.borrow());
            }
        });
    }

    ui.run()
}

#[cfg(test)]
mod tests {
    use super::{check_power_action_allowed, systemctl_verb};

    #[test]
    fn power_actions_only_map_to_restart_and_shutdown_commands() {
        assert_eq!(systemctl_verb("restart"), Ok("reboot"));
        assert_eq!(systemctl_verb("shutdown"), Ok("poweroff"));
        assert_eq!(
            systemctl_verb("anything-else"),
            Err("Unsupported power action.")
        );
    }

    #[test]
    fn nested_shell_mode_blocks_host_power_actions() {
        assert!(check_power_action_allowed(true).is_err());
        assert!(check_power_action_allowed(false).is_ok());
    }
}
