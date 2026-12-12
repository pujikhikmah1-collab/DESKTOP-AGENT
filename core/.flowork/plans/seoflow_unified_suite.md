# Implementation Plan: Unified SEOFlow Sovereign Intelligence Suite (Ubersuggest + Similarweb + VidIQ)

## 1. Objective
Transform `SEOFlow` (`/opt/floworkos/apps/seoflow/`) from a single-purpose keyword intelligence tool into a unified, all-in-one SEO & Market Intelligence Suite with three dedicated operational modes:
1. **Keyword Intelligence (Ubersuggest)**: Monthly volume, SEO difficulty, CPC, 12-month trend visualization, Google and YouTube suggestion tables.
2. **Web Traffic & Global Rank (Similarweb)**: Global Rank, monthly visits, weekly trend, server IP & host tech, and 7-day rank trajectory.
3. **Video SEO & Competitors (VidIQ)**: YouTube keyword & video URL analysis, competitor breakdown, views per hour (VPH), SEO scoring, and high-opportunity tag cloud.

---

## 2. Key Files & Context
- **Desktop Application Root**: `/opt/floworkos/apps/seoflow/`
  - `ui/index.html`: Sovereign Quantum Glass frontend (HTML5/CSS3/Vanilla JS).
  - `bin/backend.py`: Python IPC router bridging WebKit JS calls to local CLI tools.
  - `bin/app.py`: WebKit2GTK micro-webview runner.
  - `app.json` & `manifest.json`: App metadata and launcher specifications.
- **Engine Tools**:
  - `/opt/floworkos/tools/ubersuggest/run.py`: Keyword engine.
  - `/opt/floworkos/tools/similarweb/run.py`: Web traffic & rank engine.
  - `/opt/floworkos/tools/vidiq/run.py`: Video SEO & competitor engine.
- **Verification Harness**:
  - `/opt/floworkos/bin/flow-app test seoflow`: Headless WebKit initialization check (Exit Code 0).
  - Python direct backend invocation test.

---

## 3. Implementation Steps

### Phase 1: Frontend Quantum Glass UI Architecture (`ui/index.html`)
1. **Sovereign Engine Switcher (Navbar Mode Tabs)**:
   - Add a sleek 3-button mode switcher below the title bar:
     - `[ 🔍 KEYWORDS ]` (Ubersuggest)
     - `[ 🌐 WEB TRAFFIC ]` (Similarweb)
     - `[ 🎥 VIDEO SEO ]` (VidIQ)
   - Dynamic accent styling: Cyan (`#00f2fe`) for Keywords, Neon Green (`#00ff66`) for Traffic, Red (`#ff0033`) for Video SEO.
2. **Adaptive Contextual Search Bar**:
   - Dynamically adjust placeholder, input behavior, country selector visibility, and action button label based on the selected mode:
     - Keywords: "Enter keyword or topic (e.g., podcast ai, resep kue)..." + Country dropdown + "ANALYZE KEYWORD"
     - Traffic: "Enter domain name (e.g., github.com, openai.com)..." + "ANALYZE TRAFFIC"
     - Video SEO: "Enter YouTube video URL/ID or search keyword..." + "ANALYZE VIDEO / TAGS"
3. **Multi-View Panels**:
   - View 1: `viewKeywords` (Existing metrics grid, 12-month historical bar chart, Google/YouTube suggestion tabs).
   - View 2: `viewTraffic` (Similarweb metric cards: Global Rank, Estimated Monthly Visits, Weekly Trend, IP/Tech; 7-day Rank History timeline).
   - View 3: `viewVideo` (VidIQ metric cards: Average Views, Competitor Count, High-Opportunity Tag Cloud with copy pills, Top Competitor Video Table).
4. **JS Controller & IPC Binding**:
   - `window.floworkBridge.postMessage` handlers for `action: "execute"`.
   - Dispatch payload with `{ "type": "ubersuggest" | "similarweb" | "vidiq", ... }`.
   - Render routines: `renderKeywordData()`, `renderTrafficData()`, `renderVideoData()`.
   - Copy-to-clipboard tag helpers and error banner state.

### Phase 2: Backend IPC Validation & Polish (`bin/backend.py`)
1. Verify `backend.py` payload routing for all 3 actions (`ubersuggest`, `similarweb`, `vidiq`).
2. Ensure timeouts and errors return clean JSON `{ "status": "error", "error": "..." }` so the UI renders friendly error states instead of hanging.

### Phase 3: Metadata & Desktop Entry Sync
1. Update `app.json` description to "Unified Sovereign SEO, Web Traffic & Video Intelligence Suite".
2. Ensure `/usr/share/applications/seoflow.desktop` and `/opt/floworkos/apps/seoflow.desktop` reflect the unified suite branding.

---

## 4. Verification & Testing Strategy
1. **Headless WebKit Health Check**:
   - Execute `/opt/floworkos/bin/flow-app test seoflow` and verify terminal Exit Code 0.
2. **Backend IPC Verification**:
   - Run python unit invocation of `backend.execute()` for all 3 modes:
     - Keyword query: `{"type": "ubersuggest", "keyword": "ai tools", "country": "id"}`
     - Traffic query: `{"type": "similarweb", "domain": "github.com"}`
     - Video query: `{"type": "vidiq", "query": "flowork os"}`
   - Verify each returns `status: "success"` with Exit Code 0.
3. **Live Desktop Test**:
   - Launch detached via `flowork-launch seoflow` or `flow-app launch seoflow` to confirm instant startup without blocking.
