// ==============================================================================
// 👑 FLOWORK OS — SOVEREIGN MULTI-DOMAIN LINTER & NOISE-FILTERING ENGINE
// https://floworkos.com | Contributor: floworkos@gmail.com
// ==============================================================================

use std::env;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() > 1 && args[1] == "run" {
        if args.len() < 3 {
            eprintln!("Usage: flowork-lint run <command> [args...]");
            std::process::exit(1);
        }
        run_filtered_command(&args[2..]);
        return;
    }

    if args.len() > 1 && (args[1] == "--help" || args[1] == "-h") {
        print_help();
        return;
    }

    println!("==================================================================");
    println!("🔍 FLOWORK OS — SOVEREIGN SUBSYSTEM & ARTIFACT LINTER");
    println!("==================================================================");

    let mut total_errors = 0;

    // 1. Audit broken symlinks
    println!("\n[1/5] Memeriksa Broken Symlinks di /opt/floworkos...");
    let broken_symlinks = scan_broken_symlinks(Path::new("/opt/floworkos"));
    if broken_symlinks.is_empty() {
        println!("  ✓ Symlinks: Bersih (0 broken links)");
    } else {
        println!("  ✗ Ditemukan {} broken symlink:", broken_symlinks.len());
        for sym in &broken_symlinks {
            println!("    - {}", sym.display());
            total_errors += 1;
        }
    }

    // 2. Audit JSON files
    println!("\n[2/5] Memeriksa Integritas Sintaks Berkas JSON...");
    let json_errors = scan_json_files(Path::new("/opt/floworkos"));
    if json_errors.is_empty() {
        println!("  ✓ JSON: Semua berkas konfigurasi valid");
    } else {
        println!("  ✗ Ditemukan {} berkas JSON korup:", json_errors.len());
        for (f, err) in &json_errors {
            println!("    - {}: {}", f.display(), err);
            total_errors += 1;
        }
    }

    // 3. Audit Systemd WorkingDirectory Sanity
    println!("\n[3/5] Memeriksa Prasyarat Direktori Kerja Service Systemd...");
    let service_errors = scan_systemd_working_dirs();
    if service_errors.is_empty() {
        println!("  ✓ Systemd Units: Semua WorkingDirectory valid");
    } else {
        println!("  ✗ Ditemukan {} anomali direktori kerja:", service_errors.len());
        for err in &service_errors {
            println!("    - {}", err);
            total_errors += 1;
        }
    }

    // 4. Audit Rust Toolchain Dispatcher
    println!("\n[4/5] Memeriksa Integritas Toolchain Dispatcher...");
    let toolchain_ok = audit_rust_toolchain();
    if !toolchain_ok {
        total_errors += 1;
    }

    // 5. Audit Executable Shebangs in /opt/floworkos/bin
    println!("\n[5/5] Memeriksa Kesesuaian Biner & Shebang di /opt/floworkos/bin...");
    let shebang_errors = scan_bin_shebangs(Path::new("/opt/floworkos/bin"));
    if shebang_errors.is_empty() {
        println!("  ✓ Biner & Skrip: Format dan sintaks valid");
    } else {
        println!("  ✗ Ditemukan {} skrip anomali:", shebang_errors.len());
        for err in &shebang_errors {
            println!("    - {}", err);
            total_errors += 1;
        }
    }

    println!("\n==================================================================");
    if total_errors == 0 {
        println!("✓ AUDIT SELESAI: SISTEM 100% BERSIH & PRIMA (EXIT CODE 0)");
        println!("==================================================================");
        std::process::exit(0);
    } else {
        eprintln!("✗ AUDIT SELESAI: DITEMUKAN {} MASALAH (EXIT CODE 1)", total_errors);
        println!("==================================================================");
        std::process::exit(1);
    }
}

fn print_help() {
    println!("Flowork Sovereign Linter & Noise-Filtering Runner v1.0.0");
    println!("Usage:");
    println!("  flowork-lint                 Jalankan audit komprehensif sistem");
    println!("  flowork-lint run <cmd> [args] Jalankan perintah eksternal dengan auto-filter");
    println!("                               (mencegah log bloat, unduhan dependensi, dll.)");
}

fn scan_broken_symlinks(root: &Path) -> Vec<PathBuf> {
    let mut broken = Vec::new();
    walk_dir_recursive(root, &mut |path| {
        if let Ok(meta) = fs::symlink_metadata(path) {
            if meta.file_type().is_symlink() {
                if !path.exists() {
                    broken.push(path.to_path_buf());
                }
            }
        }
    });
    broken
}

fn scan_json_files(root: &Path) -> Vec<(PathBuf, String)> {
    let mut errors = Vec::new();
    walk_dir_recursive(root, &mut |path| {
        let p_str = path.to_string_lossy();
        // Ignore browser data caches, stealth profiles, or temporary app sets
        if p_str.contains("/flowork_stealth/profiles") || p_str.contains("/.cache/") {
            return;
        }
        if path.extension().and_then(|s| s.to_str()) == Some("json") {
            if let Ok(content) = fs::read_to_string(path) {
                if let Err(e) = serde_json::from_str::<serde_json::Value>(&content) {
                    errors.push((path.to_path_buf(), e.to_string()));
                }
            }
        }
    });
    errors
}

fn scan_systemd_working_dirs() -> Vec<String> {
    let mut issues = Vec::new();
    let user_systemd_dir = dirs_fallback_user_systemd();
    let dirs = vec![
        PathBuf::from("/etc/systemd/system"),
        user_systemd_dir,
    ];

    for d in dirs {
        if !d.exists() {
            continue;
        }
        if let Ok(entries) = fs::read_dir(&d) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().and_then(|s| s.to_str()) == Some("service") {
                    if let Ok(file) = File::open(&p) {
                        let reader = BufReader::new(file);
                        for line in reader.lines().flatten() {
                            let trimmed = line.trim();
                            if trimmed.starts_with("WorkingDirectory=") {
                                let target_dir = &trimmed["WorkingDirectory=".len()..];
                                let target_path = Path::new(target_dir);
                                if !target_path.exists() {
                                    issues.push(format!(
                                        "{}: WorkingDirectory '{}' tidak ditemukan di filesystem",
                                        p.display(),
                                        target_dir
                                    ));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    issues
}

fn audit_rust_toolchain() -> bool {
    let cargo_out = Command::new("cargo").arg("--version").output();
    let rustc_out = Command::new("rustc").arg("--version").output();

    match (cargo_out, rustc_out) {
        (Ok(c), Ok(r)) if c.status.success() && r.status.success() => {
            let c_ver = String::from_utf8_lossy(&c.stdout);
            let r_ver = String::from_utf8_lossy(&r.stdout);
            println!("  ✓ Cargo : {}", c_ver.trim());
            println!("  ✓ Rustc : {}", r_ver.trim());
            true
        }
        (c_res, r_res) => {
            eprintln!("  ✗ Gagal memverifikasi toolchain Rust:");
            if let Err(e) = c_res {
                eprintln!("    - Cargo error: {}", e);
            }
            if let Err(e) = r_res {
                eprintln!("    - Rustc error: {}", e);
            }
            false
        }
    }
}

fn scan_bin_shebangs(bin_dir: &Path) -> Vec<String> {
    let mut issues = Vec::new();
    if let Ok(entries) = fs::read_dir(bin_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() {
                if let Ok(mut f) = File::open(&p) {
                    let mut buf = [0u8; 512];
                    if let Ok(n) = f.read(&mut buf) {
                        if n > 2 && buf[0] == b'#' && buf[1] == b'!' {
                            // If file has null bytes or is a zipapp (e.g. PK header), skip Python AST parser
                            let has_null_bytes = buf[..n].iter().any(|&b| b == 0);
                            let is_zipapp = n >= 4 && buf[0..2] == [b'#', b'!'] && buf[..n].windows(4).any(|w| w == b"PK\x03\x04");

                            if has_null_bytes || is_zipapp {
                                continue;
                            }

                            let shebang = String::from_utf8_lossy(&buf[..n]);
                            let first_line = shebang.lines().next().unwrap_or("");
                            if first_line.contains("python") {
                                let status = Command::new("python3")
                                    .args(["-c", "import ast, sys; ast.parse(open(sys.argv[1], 'rb').read())", p.to_str().unwrap_or("")])
                                    .status();
                                if let Ok(s) = status {
                                    if !s.success() {
                                        issues.push(format!("Python syntax error pada {}", p.display()));
                                    }
                                }
                            } else if first_line.contains("bash") || first_line.contains("/sh") {
                                let status = Command::new("bash")
                                    .args(["-n", p.to_str().unwrap_or("")])
                                    .status();
                                if let Ok(s) = status {
                                    if !s.success() {
                                        issues.push(format!("Bash syntax error pada {}", p.display()));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    issues
}

fn walk_dir_recursive<F>(dir: &Path, callback: &mut F)
where
    F: FnMut(&Path),
{
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                if name.starts_with('.') || name == "node_modules" || name == "target" || name == "cache" {
                    continue;
                }
            }
            callback(&path);
            if path.is_dir() && !path.is_symlink() {
                walk_dir_recursive(&path, callback);
            }
        }
    }
}

fn dirs_fallback_user_systemd() -> PathBuf {
    if let Ok(home) = env::var("HOME") {
        PathBuf::from(home).join(".config/systemd/user")
    } else {
        PathBuf::from("/home/mrflow/.config/systemd/user")
    }
}

fn run_filtered_command(args: &[String]) {
    if args.is_empty() {
        return;
    }

    let program = &args[0];
    let prog_args = &args[1..];

    let mut child = match Command::new(program)
        .args(prog_args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            eprintln!("flowork-lint run: gagal mengeksekusi '{}': {}", program, e);
            std::process::exit(1);
        }
    };

    let mut combined_lines = Vec::new();

    if let Some(stdout) = child.stdout.take() {
        let reader = BufReader::new(stdout);
        for line in reader.lines().flatten() {
            combined_lines.push((false, line));
        }
    }

    if let Some(stderr) = child.stderr.take() {
        let reader = BufReader::new(stderr);
        for line in reader.lines().flatten() {
            combined_lines.push((true, line));
        }
    }

    let status = child.wait().unwrap_or_else(|_| std::process::exit(1));

    if status.success() {
        let summary_lines: Vec<&String> = combined_lines
            .iter()
            .map(|(_, l)| l)
            .filter(|l| {
                let trimmed = l.trim();
                !trimmed.starts_with("Downloaded ")
                    && !trimmed.starts_with("Downloading ")
                    && !trimmed.starts_with("Compiling ")
                    && !trimmed.starts_with("Checking ")
                    && !trimmed.is_empty()
            })
            .collect();

        if summary_lines.is_empty() {
            println!("✓ Selesai dengan sukses (Exit Code 0)");
        } else {
            let take_count = summary_lines.len().min(15);
            for line in &summary_lines[summary_lines.len() - take_count..] {
                println!("{}", line);
            }
        }
        std::process::exit(0);
    } else {
        eprintln!("✗ Command gagal (Exit Code {}). Menampilkan ringkasan error inti:\n", status.code().unwrap_or(1));
        
        let mut relevant_lines = Vec::new();
        for (_, line) in &combined_lines {
            let lower = line.to_lowercase();
            if lower.contains("error:")
                || lower.contains("error[")
                || lower.contains("failed")
                || lower.contains("requires rustc")
                || lower.contains("caused by")
                || lower.contains("syntaxerror")
                || lower.contains("permission denied")
            {
                relevant_lines.push(line.as_str());
            }
        }

        if relevant_lines.is_empty() {
            let take = combined_lines.len().min(20);
            for (_, line) in &combined_lines[combined_lines.len() - take..] {
                eprintln!("{}", line);
            }
        } else {
            for line in relevant_lines.iter().take(25) {
                eprintln!("{}", line);
            }
        }
        std::process::exit(status.code().unwrap_or(1));
    }
}
