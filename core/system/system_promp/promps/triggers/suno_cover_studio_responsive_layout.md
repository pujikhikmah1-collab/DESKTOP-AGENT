# SUNO COVER STUDIO RESPONSIVE 2-COLUMN LAYOUT

## 1. Context & Activation Scope
Triggered when developing, modifying, or launching Flowork Cover Studio (`suno_cover.py`, `flowork-suno-cover`, or Cover Studio UI).

## 2. Mandatory Behavioral Invariants
- **2-Column Split Architecture**: The UI MUST strictly use a 2-column layout. Column 0 contains controls, singer photo selection cards, text metadata entries, and bottom action buttons (width ~420px). Column 1 contains the 16:9 Live Cover Preview stage (`03 / HASIL COVER`).
- **Small-Display Screen Fitting**: Window default dimensions MUST dynamically query display resolution (`sw = winfo_screenwidth()`, `sh = winfo_screenheight()`) and enforce `minsize(820, 460)`. Height must never exceed 620px initially to ensure complete visibility on 1366x768 and compact laptop screens without pushing buttons offscreen.
- **Dynamic 16:9 Preview Stage**: The right preview pane must bind to container `<Configure>` events and recalculate LANCZOS thumbnail dimensions to fit available canvas space while maintaining strict 16:9 aspect ratio.
- **Compact Photo Cards**: Singer photo selection cards must use compact viewport heights (<=110px) with inline button and filename labels to keep left panel height strictly below 420px.

## 3. Strict Prohibitions
- NEVER stack Section 01, Section 02, Section 03, and footer vertically in a single column.
- NEVER set static window height >= 760px that overflows 768p monitor viewports.
- NEVER hide or clip the Buat Cover or Buka Folder action buttons beneath the screen edge.
