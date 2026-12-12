# TITLE GENERATOR CLIPBOARD & RESPONSIVE LAYOUT INVARIANTS

## 1. Context & Activation Scope
Triggered when developing, debugging, or enhancing Flowork Title Generator (`title_generator.py`, `flowork-title-gen`), generating song/video titles, or handling title clipboard copy operations.

## 2. Mandatory Behavioral Invariants
- **Bottom-Pinned Action Docking:** Always pack footer actions (`actions`), quick copy bar (`selected_bar`), and output status (`output_label`) using Tkinter `side="bottom"` BEFORE packing the results Treeview (`results_panel`) with `side="top", fill="both", expand=True`. Action buttons must never get pushed off-screen regardless of monitor height.
- **Multi-Channel Clipboard Persistence:** Any copy action must synchronize to both Tkinter clipboard (`clipboard_append` + `update`) and X11 persistent selections (`xclip -selection clipboard` and `xclip -selection primary`) so titles paste cleanly into external apps (browsers, editors, terminals).
- **Comprehensive Copy Affordances:** Title lists must provide: (1) `Salin Judul (Ctrl+C)` button, (2) `Salin Semua Judul` newline-delimited multi-copy, (3) inline selectable `JUDUL TERPILIH` entry with instant `Salin` button, (4) Treeview double-click row copy, (5) right-click popup context menu, and (6) `Ctrl+C` keyboard shortcuts.
- **Visual Feedback:** Any copy action must immediately reflect instant visual feedback (`Tersalin ✓` button text and status label checkmark with preview text).

## 3. Strict Prohibitions
- NEVER pack expandable result panels before bottom action toolbars without `side="bottom"` reservations.
- NEVER rely solely on Tkinter's volatile in-memory clipboard without syncing to system `xclip`.
- NEVER omit keyboard shortcuts (`Ctrl+C`) or double-click copy bindings on title result tables.
