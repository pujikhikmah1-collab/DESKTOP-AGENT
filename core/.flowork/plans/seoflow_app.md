# ⚡ SEOFlow: Sovereign SEO & Keyword Intelligence Desktop App Plan

## 1. Objective
Synthesize and deploy **SEOFlow** (`seoflow`), a native desktop application in Flowork OS for real-time SEO keyword research, difficulty scoring, search volume analytics, and long-tail idea discovery. Powered by our reverse-engineered headless Ubersuggest engine and Google Suggestion aggregator, SEOFlow operates 100% locally with zero Chrome browser footprint.

## 2. Key Architecture & File Hierarchy
- **Canonical Application Directory:** `/opt/floworkos/apps/seoflow/`
  - `app.json`: App metadata, category, and window geometry configuration
  - `bin/seoflow`: Standalone launcher wrapper
  - `bin/backend.py`: High-speed IPC service bridging the UI with `/usr/local/bin/ubersuggest`
  - `ui/index.html`: Sovereign Quantum Glass GUI (HTML5/Vanilla CSS/Modern JS)
  - `ui/style.css`: Obsidian Glass theme (`#000000` base, `#00ff66` and `#00f2fe` neon accents, JetBrains Mono typography)
  - `ui/app.js`: Interactive UI logic, real-time query rendering, historical bar charts, and CSV/JSON export
- **System Integration:**
  - `/usr/local/bin/seoflow` -> `/opt/floworkos/bin/seoflow`
  - `/usr/share/applications/seoflow.desktop` (Start Menu & Whisker integration)
  - Integration into Flowork Launchpad (`flowork-launchpad.py` Gio scan)
  - Entry in `/opt/floworkos/apps/apps.json`
  - Upstream sync in `/home/awenkaudico/Downloads/github uploader/upload-flowork-os.sh`

## 3. UI Features & Quantum Glass Design
1. **Search Bar & Geographic Selector:**
   - Instant search input with Enter shortcut
   - Country dropdown: Indonesia (`ID`), United States (`US`), United Kingdom (`UK`), Singapore (`SG`), Malaysia (`MY`), Australia (`AU`), Germany (`DE`), Japan (`JP`)
2. **Metric Scorecards:**
   - **Monthly Search Volume:** Large formatted integer count with trend indicator
   - **SEO Difficulty (SD):** Color-coded badge (0–29 Green "EASY", 30–59 Yellow "MEDIUM", 60–100 Red "HARD")
   - **CPC Estimator:** Real-time IDR and USD cost-per-click values
   - **Paid Difficulty (PD) & Competition Index:** Google Ads saturation score
   - **Search Intent Tag:** Informational, Navigational, Commercial, or Transactional
3. **Monthly Trend Visualizer:**
   - Responsive historical search volume histogram (past 12 months)
4. **Related Long-Tail Keyword Ideas Table:**
   - Interactive list of related keywords
   - 1-Click "Analyze" button for recursive keyword drill-down
   - 1-Click "Copy to Clipboard"
5. **Report Export:**
   - Export analysis results to CSV and JSON formats

## 4. Implementation Steps
1. **Scaffold with `flow-app`:**
   - Run `/opt/floworkos/bin/flow-app create seoflow --name "SEOFlow" --desc "Sovereign SEO & Keyword Intelligence Engine" --icon "📈" --category "Development;Network;"`.
2. **Implement Quantum Glass Frontend & Backend:**
   - Author `ui/index.html` with obsidian backdrop, neon glass cards, and high-density analytics layout.
   - Author `bin/backend.py` to stream JSON responses from `/usr/local/bin/ubersuggest`.
3. **Empirical Verification (Headless WebKit):**
   - Run `/opt/floworkos/bin/flow-app test seoflow` and verify **Exit Code 0**.
4. **System Registration & Desktop Linking:**
   - Run `/opt/floworkos/bin/flow-app register seoflow`.
   - Symlink `/opt/floworkos/bin/seoflow` to `/usr/local/bin/seoflow`.
   - Update XDG desktop database for Start Menu and Launchpad.
5. **Live Empirical Launch & Screenshot:**
   - Spawn `seoflow` detached via `flowork-launch seoflow`.
   - Verify window with `wmctrl -l`.
   - Capture desktop screenshot to `/home/awenkaudico/Pictures/Screenshots/seoflow_verified.png`.
6. **Push to GitHub Upstream:**
   - Add sync rules in `upload-flowork-os.sh` and push upstream to `flowork-os/flowork-os`.
