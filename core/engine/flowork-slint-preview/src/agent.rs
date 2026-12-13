use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::Local;

use crate::file_browser::{
    format_size, read_local_storage, read_safe_text_preview, validate_existing_dir,
    ToolCapabilities,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouterTab {
    Chats,
    Flows,
    Agents,
    Tools,
}

impl RouterTab {
    pub fn as_str(self) -> &'static str {
        match self {
            RouterTab::Chats => "chats",
            RouterTab::Flows => "flows",
            RouterTab::Agents => "agents",
            RouterTab::Tools => "tools",
        }
    }

    pub fn from_str(raw: &str) -> Self {
        match raw.to_lowercase().as_str() {
            "flows" => RouterTab::Flows,
            "agents" => RouterTab::Agents,
            "tools" => RouterTab::Tools,
            _ => RouterTab::Chats,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MessageRole {
    User,
    Agent,
}

impl MessageRole {
    pub fn as_str(self) -> &'static str {
        match self {
            MessageRole::User => "user",
            MessageRole::Agent => "agent",
        }
    }

    fn from_str(raw: &str) -> Self {
        match raw {
            "user" => MessageRole::User,
            _ => MessageRole::Agent,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentMessage {
    pub id: String,
    pub role: MessageRole,
    pub body: String,
    pub checklist_text: String,
    pub code_lang: String,
    pub code_snippet: String,
    pub attachment_label: String,
    pub timestamp_display: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentSession {
    pub id: String,
    pub title: String,
    pub updated_epoch: i64,
    pub updated_display: String,
    pub messages: Vec<AgentMessage>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentFlowItem {
    pub id: String,
    pub title: String,
    pub description: String,
    pub prompt: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentProfileItem {
    pub id: String,
    pub name: String,
    pub status: String,
    pub detail: String,
    pub active: bool,
    pub available: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentToolStatus {
    pub name: String,
    pub status: String,
    pub available: bool,
}

#[derive(Debug, Clone)]
pub struct AgentController {
    config_root: PathBuf,
    pub chat_open: bool,
    pub router_tab: RouterTab,
    pub history_query: String,
    pub sessions: Vec<AgentSession>,
    pub active_session_id: String,
    pub attached_path: Option<PathBuf>,
    pub notice_message: String,
    next_seq: u64,
}

impl AgentController {
    pub fn load(config_root: PathBuf) -> Self {
        let mut sessions = load_sessions(&config_root);
        let active_session_id = if let Some(first) = sessions.first() {
            first.id.clone()
        } else {
            let initial = Self::make_empty_session(1, "New workspace session");
            let id = initial.id.clone();
            sessions.push(initial);
            id
        };

        Self {
            config_root,
            chat_open: false,
            router_tab: RouterTab::Chats,
            history_query: String::new(),
            sessions,
            active_session_id,
            attached_path: None,
            notice_message: String::new(),
            next_seq: 100,
        }
    }

    fn make_empty_session(seq: u64, title: &str) -> AgentSession {
        let now_epoch = unix_now();
        AgentSession {
            id: format!("sess-{}-{}", now_epoch, seq),
            title: title.to_string(),
            updated_epoch: now_epoch,
            updated_display: Local::now().format("%H:%M").to_string(),
            messages: Vec::new(),
        }
    }

    pub fn active_session(&self) -> Option<&AgentSession> {
        self.sessions
            .iter()
            .find(|s| s.id == self.active_session_id)
            .or_else(|| self.sessions.first())
    }

    pub fn active_session_title(&self) -> String {
        self.active_session()
            .map(|s| s.title.clone())
            .unwrap_or_else(|| "New workspace session".to_string())
    }

    pub fn toggle_chat(&mut self) -> bool {
        self.chat_open = !self.chat_open;
        self.notice_message.clear();
        self.chat_open
    }

    pub fn open_chat(&mut self) {
        self.chat_open = true;
    }

    pub fn close_chat(&mut self) {
        self.chat_open = false;
    }

    pub fn create_new_chat(&mut self) -> String {
        self.next_seq += 1;
        let session = Self::make_empty_session(self.next_seq, "New workspace session");
        let id = session.id.clone();
        self.sessions.insert(0, session);
        self.active_session_id = id.clone();
        self.router_tab = RouterTab::Chats;
        self.chat_open = true;
        self.notice_message.clear();
        let _ = save_sessions(&self.config_root, &self.sessions);
        id
    }

    pub fn select_session(&mut self, session_id: &str) -> bool {
        if self.sessions.iter().any(|s| s.id == session_id) {
            self.active_session_id = session_id.to_string();
            self.router_tab = RouterTab::Chats;
            self.chat_open = true;
            self.notice_message.clear();
            true
        } else {
            false
        }
    }

    pub fn delete_session(&mut self, session_id: &str) {
        if self.sessions.len() <= 1 {
            if let Some(only) = self.sessions.first_mut() {
                only.title = "New workspace session".to_string();
                only.messages.clear();
                only.updated_epoch = unix_now();
                only.updated_display = Local::now().format("%H:%M").to_string();
            }
        } else {
            self.sessions.retain(|s| s.id != session_id);
            if self.active_session_id == session_id {
                if let Some(first) = self.sessions.first() {
                    self.active_session_id = first.id.clone();
                }
            }
        }
        let _ = save_sessions(&self.config_root, &self.sessions);
    }

    pub fn filtered_sessions(&self) -> Vec<&AgentSession> {
        let q = self.history_query.trim().to_lowercase();
        if q.is_empty() {
            return self.sessions.iter().collect();
        }
        self.sessions
            .iter()
            .filter(|s| {
                s.title.to_lowercase().contains(&q)
                    || s.messages
                        .iter()
                        .any(|m| m.body.to_lowercase().contains(&q))
            })
            .collect()
    }

    pub fn attach_path(&mut self, path: Option<PathBuf>) {
        self.attached_path = path;
    }

    pub fn attached_label(&self) -> String {
        let Some(path) = &self.attached_path else {
            return String::new();
        };
        path.file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path.display().to_string())
    }

    /// Sends a prompt from EITHER the collapsed dock OR the expanded chat panel.
    /// Automatically opens the chat overlay, appends user + agent messages, and persists history.
    pub fn submit_prompt(
        &mut self,
        raw_prompt: &str,
        workspace_dir: &Path,
        caps: &ToolCapabilities,
    ) -> Result<(), String> {
        let prompt = raw_prompt.trim();
        if prompt.is_empty() {
            return Err("Prompt cannot be empty.".to_string());
        }

        // Sending from collapsed state transitions directly into expanded chat view
        self.chat_open = true;
        self.router_tab = RouterTab::Chats;
        self.notice_message.clear();

        if !self.sessions.iter().any(|s| s.id == self.active_session_id) {
            self.create_new_chat();
        }

        let now_str = Local::now().format("%H:%M").to_string();
        let now_epoch = unix_now();
        let attachment_label = self.attached_label();
        let attached_path = self.attached_path.clone();

        self.next_seq += 1;
        let user_msg = AgentMessage {
            id: format!("msg-u-{}", self.next_seq),
            role: MessageRole::User,
            body: prompt.to_string(),
            checklist_text: String::new(),
            code_lang: String::new(),
            code_snippet: String::new(),
            attachment_label: attachment_label.clone(),
            timestamp_display: now_str.clone(),
        };

        let reply =
            generate_local_agent_reply(prompt, workspace_dir, attached_path.as_deref(), caps);

        self.next_seq += 1;
        let formatted_checklist = reply
            .checklist_lines
            .iter()
            .map(|line| format!("✓ {}", line))
            .collect::<Vec<_>>()
            .join("\n");
        let agent_msg = AgentMessage {
            id: format!("msg-a-{}", self.next_seq),
            role: MessageRole::Agent,
            body: reply.body,
            checklist_text: formatted_checklist,
            code_lang: reply.code_lang,
            code_snippet: reply.code_snippet,
            attachment_label: String::new(),
            timestamp_display: Local::now().format("%H:%M").to_string(),
        };

        if let Some(pos) = self
            .sessions
            .iter()
            .position(|s| s.id == self.active_session_id)
        {
            let session = &mut self.sessions[pos];
            if session.messages.is_empty() || session.title == "New workspace session" {
                session.title = derive_session_title(prompt);
            }
            session.updated_epoch = now_epoch;
            session.updated_display = now_str;
            session.messages.push(user_msg);
            session.messages.push(agent_msg);

            // Bubble most recently used session to the top
            if pos > 0 {
                let moved = self.sessions.remove(pos);
                self.sessions.insert(0, moved);
            }
        }

        self.attached_path = None;
        let _ = save_sessions(&self.config_root, &self.sessions);
        Ok(())
    }
}

pub fn default_flow_presets() -> Vec<AgentFlowItem> {
    vec![
        AgentFlowItem {
            id: "flow_summarize".to_string(),
            title: "Summarize active project".to_string(),
            description: "Scan current workspace files & manifest locally.".to_string(),
            prompt: "Summarize active project".to_string(),
        },
        AgentFlowItem {
            id: "flow_resources".to_string(),
            title: "Inspect system resources".to_string(),
            description: "Read local Linux memory, CPU load, and mounted disk usage.".to_string(),
            prompt: "Optimize system resources".to_string(),
        },
        AgentFlowItem {
            id: "flow_boilerplate".to_string(),
            title: "Generate Slint UI boilerplate".to_string(),
            description: "Emit a clean Slint 1.19.1 component template.".to_string(),
            prompt: "Generate UI boilerplate".to_string(),
        },
        AgentFlowItem {
            id: "flow_slint_list".to_string(),
            title: "Inspect Slint & Rust files".to_string(),
            description: "List .slint and .rs source files in active folder.".to_string(),
            prompt: "Inspect workspace files".to_string(),
        },
    ]
}

pub fn build_agent_profiles(workspace_dir: &Path) -> Vec<AgentProfileItem> {
    let dir_name = workspace_dir
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| workspace_dir.display().to_string());
    vec![
        AgentProfileItem {
            id: "local_workspace".to_string(),
            name: "Desktop Workspace Agent".to_string(),
            status: "ACTIVE (Local Rust)".to_string(),
            detail: format!("Safe read-only inspection bound to '{}'", dir_name),
            active: true,
            available: true,
        },
        AgentProfileItem {
            id: "remote_llm".to_string(),
            name: "External LLM Provider".to_string(),
            status: "UNWIRED".to_string(),
            detail: "Remote AI/LLM HTTP client belum tersambung di preview lokal ini.".to_string(),
            active: false,
            available: false,
        },
        AgentProfileItem {
            id: "voice_stt".to_string(),
            name: "Voice Input (STT)".to_string(),
            status: "UNWIRED".to_string(),
            detail: "Backend mikrofon/speech-to-text belum tersambung.".to_string(),
            active: false,
            available: false,
        },
    ]
}

pub fn build_tool_statuses(caps: &ToolCapabilities) -> Vec<AgentToolStatus> {
    vec![
        AgentToolStatus {
            name: "Workspace FS Reader".to_string(),
            status: "Ready (Rust std::fs)".to_string(),
            available: true,
        },
        AgentToolStatus {
            name: "Slint Viewer".to_string(),
            status: if caps.slint_viewer_available {
                "Available (slint-viewer)".to_string()
            } else {
                "Not found in PATH".to_string()
            },
            available: caps.slint_viewer_available,
        },
        AgentToolStatus {
            name: "Code Editor".to_string(),
            status: caps
                .preferred_editor
                .as_ref()
                .map(|(label, bin)| format!("{} ({})", label, bin))
                .unwrap_or_else(|| "Not found in PATH".to_string()),
            available: caps.preferred_editor.is_some(),
        },
        AgentToolStatus {
            name: "Terminal Emulator".to_string(),
            status: caps
                .preferred_terminal
                .as_ref()
                .map(|(label, bin)| format!("{} ({})", label, bin))
                .unwrap_or_else(|| "Not found in PATH".to_string()),
            available: caps.preferred_terminal.is_some(),
        },
        AgentToolStatus {
            name: "Desktop Trash (gio)".to_string(),
            status: if caps.gio_available {
                "Available (gio trash)".to_string()
            } else {
                "Not found in PATH".to_string()
            },
            available: caps.gio_available,
        },
        AgentToolStatus {
            name: "Archive Support".to_string(),
            status: format!(
                "Safe ZIP/TAR/TAR.GZ extraction built in • tar compression: {}",
                if caps.tar_available {
                    "available"
                } else {
                    "not installed"
                }
            ),
            available: true,
        },
    ]
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct LocalReply {
    body: String,
    checklist_lines: Vec<String>,
    code_lang: String,
    code_snippet: String,
}

fn generate_local_agent_reply(
    prompt: &str,
    workspace_dir: &Path,
    attached_path: Option<&Path>,
    caps: &ToolCapabilities,
) -> LocalReply {
    let lower = prompt.to_lowercase();

    // 1. If a file is explicitly attached, inspect it safely first
    if let Some(attached) = attached_path {
        if attached.is_file() {
            return inspect_single_file_reply(prompt, attached);
        }
    }

    // 2. Check if prompt mentions a concrete filename located inside workspace_dir (no path traversal)
    if let Some(found) = find_mentioned_workspace_file(prompt, workspace_dir) {
        return inspect_single_file_reply(prompt, &found);
    }

    // 3. System resources inspection (real Linux /proc + df)
    if lower.contains("resource")
        || lower.contains("memory")
        || lower.contains("ram")
        || lower.contains("cpu")
        || lower.contains("disk")
        || lower.contains("optimize system")
    {
        return build_system_resources_reply();
    }

    // 4. Slint UI boilerplate generator
    if lower.contains("boilerplate")
        || lower.contains("template")
        || lower.contains("generate ui")
        || lower.contains("component")
    {
        return build_ui_boilerplate_reply(prompt);
    }

    // 5. Project summary / workspace inspection
    if lower.contains("summarize")
        || lower.contains("summary")
        || lower.contains("project")
        || lower.contains("workspace")
        || lower.contains("inspect")
        || lower.contains("list")
        || lower.contains("folder")
    {
        return build_workspace_summary_reply(workspace_dir);
    }

    // 6. Honest fallback explaining local mode & real available local capabilities
    let dir_display = workspace_dir.display().to_string();
    let mut checklist = vec![
        format!("Workspace aktif: {}", dir_display),
        "Mode lokal aktif (tidak menjalankan shell dari input pengguna).".to_string(),
    ];
    if let Some((editor, _)) = &caps.preferred_editor {
        checklist.push(format!("Editor terdeteksi: {}", editor));
    }

    LocalReply {
        body: format!(
            "Prompt diterima: \"{}\".\n\nBackend LLM eksternal belum tersambung di preview lokal ini, jadi Desktop Agent menjalankan inspeksi workspace lokal secara aman.\nCoba perintah lokal seperti \"Summarize active project\", \"Optimize system resources\", \"Generate UI boilerplate\", atau lampirkan file dengan ikon klip kertas.",
            prompt
        ),
        checklist_lines: checklist,
        code_lang: String::new(),
        code_snippet: String::new(),
    }
}

fn inspect_single_file_reply(prompt: &str, file_path: &Path) -> LocalReply {
    let name = file_path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| file_path.display().to_string());
    let size_str = fs::metadata(file_path)
        .map(|m| format_size(m.len()))
        .unwrap_or_else(|_| "unknown".to_string());
    let lang = file_path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_lowercase())
        .unwrap_or_else(|| "text".to_string());

    match read_safe_text_preview(file_path) {
        Ok(snippet) => {
            let line_count = snippet.lines().count();
            let preview_excerpt: String = snippet.lines().take(18).collect::<Vec<_>>().join("\n");
            LocalReply {
                body: format!(
                    "Inspected `{}` for prompt: \"{}\".\nRead-only bounded inspection succeeded without executing file contents.",
                    name, prompt
                ),
                checklist_lines: vec![
                    format!("File size: {}", size_str),
                    format!("Preview lines loaded: {} (bounded safe reader)", line_count),
                    format!("Path: {}", file_path.display()),
                ],
                code_lang: lang,
                code_snippet: preview_excerpt,
            }
        }
        Err(reason) => LocalReply {
            body: format!("Inspected `{}` ({}).\n{}", name, size_str, reason),
            checklist_lines: vec![format!("Path: {}", file_path.display())],
            code_lang: String::new(),
            code_snippet: String::new(),
        },
    }
}

fn find_mentioned_workspace_file(prompt: &str, workspace_dir: &Path) -> Option<PathBuf> {
    let Ok(canonical_dir) = validate_existing_dir(workspace_dir) else {
        return None;
    };
    for raw_token in prompt.split_whitespace() {
        let cleaned = raw_token.trim_matches(|c: char| {
            matches!(
                c,
                '`' | '"' | '\'' | ',' | '.' | ';' | ':' | '(' | ')' | '[' | ']'
            )
        });
        if cleaned.is_empty()
            || cleaned.contains('/')
            || cleaned.contains('\\')
            || cleaned.contains("..")
            || !cleaned.contains('.')
        {
            continue;
        }
        let direct = canonical_dir.join(cleaned);
        if direct.is_file() {
            if let Ok(canon) = fs::canonicalize(&direct) {
                if canon.starts_with(&canonical_dir) {
                    return Some(canon);
                }
            }
        }
        // Also check common `ui/` and `src/` subdirectories safely
        for sub in ["ui", "src"] {
            let nested = canonical_dir.join(sub).join(cleaned);
            if nested.is_file() {
                if let Ok(canon) = fs::canonicalize(&nested) {
                    if canon.starts_with(&canonical_dir) {
                        return Some(canon);
                    }
                }
            }
        }
    }
    None
}

fn build_workspace_summary_reply(workspace_dir: &Path) -> LocalReply {
    let Ok(canonical_dir) = validate_existing_dir(workspace_dir) else {
        return LocalReply {
            body: format!(
                "Cannot inspect workspace '{}': directory is not accessible.",
                workspace_dir.display()
            ),
            checklist_lines: Vec::new(),
            code_lang: String::new(),
            code_snippet: String::new(),
        };
    };

    let mut dir_count = 0usize;
    let mut file_count = 0usize;
    let mut slint_files = Vec::new();
    let mut rust_files = Vec::new();
    let mut top_names = Vec::new();

    if let Ok(entries) = fs::read_dir(&canonical_dir) {
        for entry in entries.flatten().take(120) {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            if path.is_dir() {
                dir_count += 1;
                if top_names.len() < 8 {
                    top_names.push(format!("{}/", name));
                }
                if matches!(name.as_str(), "ui" | "src") {
                    if let Ok(sub_entries) = fs::read_dir(&path) {
                        for sub in sub_entries.flatten().take(60) {
                            let sp = sub.path();
                            let sn = sub.file_name().to_string_lossy().to_string();
                            if sn.ends_with(".slint") {
                                slint_files.push(format!("{}/{}", name, sn));
                            } else if sn.ends_with(".rs") {
                                rust_files.push(format!("{}/{}", name, sn));
                            } else if sp.is_file() {
                                file_count += 1;
                            }
                        }
                    }
                }
            } else {
                file_count += 1;
                if top_names.len() < 8 {
                    top_names.push(name.clone());
                }
                if name.ends_with(".slint") {
                    slint_files.push(name);
                } else if name.ends_with(".rs") {
                    rust_files.push(name);
                }
            }
        }
    }

    slint_files.sort();
    rust_files.sort();
    top_names.sort();

    let total_files = file_count + slint_files.len() + rust_files.len();
    let has_cargo = canonical_dir.join("Cargo.toml").is_file();
    let has_pkg = canonical_dir.join("package.json").is_file();

    let mut checklist = vec![
        format!(
            "Directories: {} • Indexed files: {}",
            dir_count, total_files
        ),
        format!(
            "Slint UI files: {} • Rust source files: {}",
            slint_files.len(),
            rust_files.len()
        ),
    ];
    if has_cargo {
        checklist.push("Detected Rust Cargo manifest (Cargo.toml)".to_string());
    } else if has_pkg {
        checklist.push("Detected Node manifest (package.json)".to_string());
    }

    let mut snippet_lines = Vec::new();
    if !slint_files.is_empty() {
        snippet_lines.push("// Slint UI modules".to_string());
        for f in slint_files.iter().take(6) {
            snippet_lines.push(format!("  - {}", f));
        }
    }
    if !rust_files.is_empty() {
        snippet_lines.push("// Rust modules".to_string());
        for f in rust_files.iter().take(6) {
            snippet_lines.push(format!("  - {}", f));
        }
    }
    if snippet_lines.is_empty() && !top_names.is_empty() {
        snippet_lines.push("// Top-level entries".to_string());
        for n in top_names.iter().take(8) {
            snippet_lines.push(format!("  - {}", n));
        }
    }

    LocalReply {
        body: format!(
            "Workspace summary for `{}` (read-only local scan):",
            canonical_dir.display()
        ),
        checklist_lines: checklist,
        code_lang: if !snippet_lines.is_empty() {
            "workspace".to_string()
        } else {
            String::new()
        },
        code_snippet: snippet_lines.join("\n"),
    }
}

fn build_system_resources_reply() -> LocalReply {
    let mut checklist = Vec::new();

    if let Ok(meminfo) = fs::read_to_string("/proc/meminfo") {
        let mut total_kb = None;
        let mut avail_kb = None;
        for line in meminfo.lines() {
            if let Some(rest) = line.strip_prefix("MemTotal:") {
                total_kb = rest
                    .split_whitespace()
                    .next()
                    .and_then(|v| v.parse::<u64>().ok());
            } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
                avail_kb = rest
                    .split_whitespace()
                    .next()
                    .and_then(|v| v.parse::<u64>().ok());
            }
        }
        if let (Some(total), Some(avail)) = (total_kb, avail_kb) {
            let used = total.saturating_sub(avail);
            checklist.push(format!(
                "RAM: {} used / {} total ({} available)",
                format_size(used * 1024),
                format_size(total * 1024),
                format_size(avail * 1024)
            ));
        }
    }

    if let Ok(loadavg) = fs::read_to_string("/proc/loadavg") {
        let parts: Vec<&str> = loadavg.split_whitespace().take(3).collect();
        if !parts.is_empty() {
            checklist.push(format!(
                "CPU Load Average (1m / 5m / 15m): {}",
                parts.join(" / ")
            ));
        }
    }

    let volumes = read_local_storage();
    for vol in volumes.iter().take(2) {
        checklist.push(format!("Storage {}: {}", vol.name, vol.usage_display));
    }

    if checklist.is_empty() {
        checklist.push("Linux /proc & df metrics unavailable on this host.".to_string());
    }

    LocalReply {
        body: "Live local system resource snapshot (read-only, no automatic process killing):"
            .to_string(),
        checklist_lines: checklist,
        code_lang: String::new(),
        code_snippet: String::new(),
    }
}

fn build_ui_boilerplate_reply(prompt: &str) -> LocalReply {
    let component_name =
        extract_pascal_identifier(prompt).unwrap_or_else(|| "FloworkPanel".to_string());
    let snippet = format!(
        "import {{ FloworkTheme }} from \"theme.slint\";\n\nexport component {} inherits Rectangle {{\n    in property <string> title: \"{}\";\n    in-out property <bool> active: false;\n    callback triggered();\n\n    border-radius: 12px;\n    background: FloworkTheme.glass-surface;\n    border-width: 1px;\n    border-color: root.active ? FloworkTheme.accent-cyan : FloworkTheme.glass-border-subtle;\n\n    VerticalLayout {{\n        padding: 14px;\n        spacing: 8px;\n        Text {{ text: root.title; color: FloworkTheme.text-primary; font-size: 14px; font-weight: 600; }}\n    }}\n}}",
        component_name, component_name
    );

    LocalReply {
        body: format!(
            "Generated Slint 1.19.1 glass component boilerplate `{}` using existing `FloworkTheme` tokens.",
            component_name
        ),
        checklist_lines: vec![
            "Compatible with Slint 1.19.1 declarative syntax".to_string(),
            "No unsupported blur filters or external widget dependencies".to_string(),
        ],
        code_lang: "slint".to_string(),
        code_snippet: snippet,
    }
}

fn extract_pascal_identifier(prompt: &str) -> Option<String> {
    for word in prompt.split_whitespace() {
        let clean: String = word.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
        if clean.len() >= 3
            && clean
                .chars()
                .next()
                .map(|c| c.is_ascii_uppercase())
                .unwrap_or(false)
            && !matches!(
                clean.as_str(),
                "Generate" | "Create" | "Build" | "Make" | "Slint" | "UI" | "Component"
            )
        {
            return Some(clean);
        }
    }
    None
}

fn derive_session_title(prompt: &str) -> String {
    let trimmed = prompt.trim();
    let max_chars = 36;
    if trimmed.chars().count() <= max_chars {
        trimmed.to_string()
    } else {
        let mut s: String = trimmed.chars().take(max_chars - 1).collect();
        s.push('…');
        s
    }
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

// --- Lightweight zero-dependency local persistence for Agent sessions ---

fn escape_field(raw: &str) -> String {
    raw.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
        .replace('\r', "")
}

fn unescape_field(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('\\') => out.push('\\'),
                Some(other) => {
                    out.push('\\');
                    out.push(other);
                }
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

pub fn save_sessions(config_root: &Path, sessions: &[AgentSession]) -> Result<(), String> {
    fs::create_dir_all(config_root)
        .map_err(|err| format!("Failed to create config dir: {}", err))?;

    let mut out = String::new();
    for s in sessions.iter().take(40) {
        out.push_str(&format!(
            "S\t{}\t{}\t{}\t{}\n",
            escape_field(&s.id),
            escape_field(&s.title),
            s.updated_epoch,
            escape_field(&s.updated_display)
        ));
        for m in &s.messages {
            out.push_str(&format!(
                "M\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                escape_field(&m.id),
                m.role.as_str(),
                escape_field(&m.body),
                escape_field(&m.checklist_text),
                escape_field(&m.code_lang),
                escape_field(&m.code_snippet),
                escape_field(&m.attachment_label),
                escape_field(&m.timestamp_display)
            ));
        }
    }

    fs::write(config_root.join("agent_sessions.dat"), out)
        .map_err(|err| format!("Failed to persist agent sessions: {}", err))
}

pub fn load_sessions(config_root: &Path) -> Vec<AgentSession> {
    let Ok(raw) = fs::read_to_string(config_root.join("agent_sessions.dat")) else {
        return Vec::new();
    };
    let mut sessions: Vec<AgentSession> = Vec::new();

    for line in raw.lines() {
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.is_empty() {
            continue;
        }
        match cols[0] {
            "S" if cols.len() >= 5 => {
                sessions.push(AgentSession {
                    id: unescape_field(cols[1]),
                    title: unescape_field(cols[2]),
                    updated_epoch: cols[3].parse::<i64>().unwrap_or(0),
                    updated_display: unescape_field(cols[4]),
                    messages: Vec::new(),
                });
            }
            "M" if cols.len() >= 9 => {
                if let Some(last) = sessions.last_mut() {
                    last.messages.push(AgentMessage {
                        id: unescape_field(cols[1]),
                        role: MessageRole::from_str(cols[2]),
                        body: unescape_field(cols[3]),
                        checklist_text: unescape_field(cols[4]),
                        code_lang: unescape_field(cols[5]),
                        code_snippet: unescape_field(cols[6]),
                        attachment_label: unescape_field(cols[7]),
                        timestamp_display: unescape_field(cols[8]),
                    });
                }
            }
            _ => {}
        }
    }

    sessions
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    fn make_sandbox(label: &str) -> PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock valid")
            .as_nanos();
        let dir = env::temp_dir().join(format!(
            "flowork_agent_test_{}_{}_{}",
            label,
            std::process::id(),
            stamp
        ));
        fs::create_dir_all(&dir).expect("create sandbox");
        dir
    }

    fn test_caps() -> ToolCapabilities {
        ToolCapabilities {
            gio_available: true,
            tar_available: true,
            unzip_available: true,
            xdg_open_available: true,
            slint_viewer_available: false,
            preferred_editor: Some(("VS Code".into(), "code".into())),
            preferred_terminal: Some(("Foot".into(), "foot".into())),
            open_with_apps: vec![("VS Code".into(), "code".into())],
            system_clipboard_tool: None,
        }
    }

    #[test]
    fn submitting_prompt_from_closed_chat_opens_chat_and_appends_exchange() {
        let root = make_sandbox("closed_submit");
        let cfg = root.join("cfg");
        let mut ctrl = AgentController::load(cfg);
        assert!(!ctrl.chat_open);

        ctrl.submit_prompt("Generate UI boilerplate", &root, &test_caps())
            .expect("submit succeeds");

        assert!(ctrl.chat_open);
        let active = ctrl.active_session().expect("active session");
        assert_eq!(active.messages.len(), 2);
        assert_eq!(active.messages[0].role, MessageRole::User);
        assert_eq!(active.messages[1].role, MessageRole::Agent);
        assert_eq!(active.messages[1].code_lang, "slint");
        assert!(active.messages[1].code_snippet.contains("export component"));

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn submitting_prompt_while_open_preserves_history_and_rejects_empty() {
        let root = make_sandbox("open_submit");
        let cfg = root.join("cfg");
        let mut ctrl = AgentController::load(cfg);
        ctrl.open_chat();

        assert!(ctrl.submit_prompt("   ", &root, &test_caps()).is_err());

        ctrl.submit_prompt("Summarize active project", &root, &test_caps())
            .expect("first prompt ok");
        ctrl.submit_prompt("Optimize system resources", &root, &test_caps())
            .expect("second prompt ok");

        let active = ctrl.active_session().expect("active session");
        assert_eq!(active.messages.len(), 4);

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn new_chat_and_history_search_filter_work() {
        let root = make_sandbox("history");
        let cfg = root.join("cfg");
        let mut ctrl = AgentController::load(cfg);

        ctrl.submit_prompt("Summarize active project", &root, &test_caps())
            .unwrap();
        let first_id = ctrl.active_session_id.clone();

        let second_id = ctrl.create_new_chat();
        assert_ne!(first_id, second_id);
        ctrl.submit_prompt("Generate AudioMixer boilerplate", &root, &test_caps())
            .unwrap();

        ctrl.history_query = "AudioMixer".to_string();
        let filtered = ctrl.filtered_sessions();
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].id, second_id);

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn summarize_project_reads_real_workspace_files_and_blocks_traversal() {
        let root = make_sandbox("workspace_scan");
        let cfg = root.join("cfg");
        let ui_dir = root.join("ui");
        fs::create_dir(&ui_dir).unwrap();
        fs::write(root.join("Cargo.toml"), b"[package]\nname = \"demo\"\n").unwrap();
        fs::write(
            ui_dir.join("main_view.slint"),
            b"export component MainView {}",
        )
        .unwrap();

        let mut ctrl = AgentController::load(cfg);
        ctrl.submit_prompt("Summarize active project", &root, &test_caps())
            .unwrap();
        let summary_msg = &ctrl.active_session().unwrap().messages[1];
        assert!(summary_msg.checklist_text.contains("Slint UI files: 1"));
        assert!(summary_msg.code_snippet.contains("ui/main_view.slint"));

        // Direct file mention inside workspace succeeds safely
        ctrl.submit_prompt("Inspect main_view.slint", &root, &test_caps())
            .unwrap();
        let file_msg = &ctrl.active_session().unwrap().messages[3];
        assert_eq!(file_msg.code_lang, "slint");
        assert!(file_msg.code_snippet.contains("export component MainView"));

        // Traversal attempt is never read as a file
        assert!(find_mentioned_workspace_file("Inspect ../../etc/passwd", &root).is_none());

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn sessions_persist_and_reload_multiline_code_blocks_cleanly() {
        let root = make_sandbox("persist_sessions");
        let cfg = root.join("cfg");
        {
            let mut ctrl = AgentController::load(cfg.clone());
            ctrl.submit_prompt("Generate WaveformCard boilerplate", &root, &test_caps())
                .unwrap();
        }

        let reloaded = AgentController::load(cfg);
        assert_eq!(reloaded.sessions.len(), 1);
        assert_eq!(reloaded.sessions[0].messages.len(), 2);
        let agent_msg = &reloaded.sessions[0].messages[1];
        assert_eq!(agent_msg.code_lang, "slint");
        assert!(agent_msg
            .code_snippet
            .contains("export component WaveformCard"));
        assert!(agent_msg.code_snippet.contains('\n'));

        fs::remove_dir_all(&root).unwrap();
    }
}
