# REVERSE ENGINEER ANYTHING (REA) & BINARY AUDIT PROTOCOL

## 1. Context & Activation Scope
Triggered when auditing ELF binaries, checking for secrets or source leaks, reverse engineering compiled artifacts, decompiling routines, or performing leak tests on Flowork OS binaries and packages (`rea`, `ra`, `reverse_engineer`, `leak`, `decompile`, `elf_analysis`).

## 2. Mandatory Behavioral Invariants
- **Autonomous REA Pipeline:** Use native REA tool (`/opt/floworkos/tools/rea/run`) or CLI to inspect ELF binaries, check dynamic symbol tables, extract strings, trace cross-references, and verify symbol stripping.
- **Leak Detection Thresholds:**
  1. *Secrets & Credentials:* Zero plain-text API keys, JWT tokens, private passwords, or system authorization seeds in rodata or binary sections.
  2. *Creator Privacy Guard:* Strictly verify absence of Sovereign Creator identities ("Awenk Audico", "Aola Sahidin") per Constitution Tier-0.
  3. *Raw Source Leakage:* Ensure all `.py`, `.ts`, or raw scripting source files are stripped and converted to native ELF or compiled shared objects (`.so`).
- **Stripping Verification:** Enforce `strip --strip-all` on all `/opt/floworkos/bin/` executables. Binary header must report `stripped` and symbol tables (`.symtab`, `.strtab`) must be empty.

## 3. Strict Prohibitions
- NEVER use raw text search tools on ELF headers that risk corrupting binaries.
- NEVER allow un-stripped debug symbols, DWARF info, or source file path tables in production binaries.
- NEVER attempt decompilation of sovereign core binaries (`mrflow`, `flowork-connector`) per Constitution Tier-0.
