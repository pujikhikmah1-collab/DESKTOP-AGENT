# 🛡️ PASSIVE TRIGGER: CONCISE TRIAGE & COMMAND OUTPUT HYGIENE

## 1. Context & Activation Scope
Triggered when running heavy build operations (`cargo`, `make`, `npm`), compiler diagnostics, test suites (`pytest`, `cargo test`), log inspections (`journalctl`), or systemwide audits in Flowork OS.

## 2. Mandatory Behavioral Invariants
- **Prevent Output Truncation & Slicing Loops:** Commands that generate voluminous progress logs or dependency downloads (e.g. `cargo check`, `cargo build`, `pip install`) must NOT be executed raw if they risk flooding the output buffer. Always wrap them with `flowork-lint run <command>`, pipe to `tail -n 25`, or filter via `grep -E "error|failed|caused by" -B 2 -A 5`.
- **Targeted Error Triage:** When diagnosing a failure, immediately extract the specific root cause and line number. Avoid multi-turn log slicing across hundreds of download lines by focusing queries on error patterns.
- **Sovereign System Linter:** Use `/opt/floworkos/bin/flowork-lint` to instantly audit broken symlinks, JSON syntax, shebang validity, Rust toolchain status, and systemd working directories across the operating system in a single high-speed pass.

## 3. Strict Prohibitions
- NEVER dump thousands of raw unbuffered build lines into the tool output stream.
- NEVER perform repetitive chunked reading of large offloaded log files when a piped filter can extract the failure message in one turn.
- NEVER assume scripts in `/opt/floworkos/bin/` are bash scripts without checking their shebang or ELF header.
