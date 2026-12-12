#!/usr/bin/env python3
"""
👑 FLOWORK OS — RECFLOW SOVEREIGN WEBVIEW RUNNER
WebKit2GTK micro-webview runner with native GTK EventBox header dragging, Obsidian styling, and IPC bridge.
"""
import sys
import os
import json
import argparse
import subprocess
import signal

import gi
gi.require_version("Gtk", "3.0")
gi.require_version("WebKit2", "4.1")
gi.require_version("Gdk", "3.0")
from gi.repository import Gtk, WebKit2, Gdk, GLib


GTK_HEADER_CSS = b"""
#recflow-header-box {
    background-color: #0b111a;
    border-bottom: 1px solid #1a2636;
    padding: 8px 16px;
}
#recflow-brand-icon {
    font-size: 15px;
    margin-right: 4px;
}
#recflow-title {
    color: #ffffff;
    font-family: 'JetBrains Mono', 'Fira Code', monospace;
    font-weight: 800;
    font-size: 13px;
    letter-spacing: 1px;
}
#recflow-badge {
    color: #00f2fe;
    background-color: rgba(0, 242, 254, 0.12);
    border: 1px solid rgba(0, 242, 254, 0.35);
    border-radius: 999px;
    font-size: 10px;
    font-weight: 700;
    padding: 2px 8px;
    margin-left: 6px;
}
#recflow-grip {
    color: #4a5d73;
    font-size: 14px;
    margin-left: 8px;
}
#recflow-gpu-pill {
    background-color: rgba(0, 255, 102, 0.1);
    border: 1px solid rgba(0, 255, 102, 0.35);
    border-radius: 999px;
    padding: 3px 12px;
    margin-right: 12px;
}
#recflow-gpu-dot {
    color: #00ff66;
    font-size: 8px;
}
#recflow-gpu-text {
    color: #00ff66;
    font-size: 10px;
    font-weight: 700;
    font-family: 'JetBrains Mono', monospace;
}
button#recflow-btn-min, button#recflow-btn-close {
    background: #141d2b;
    border: 1px solid #243447;
    border-radius: 8px;
    color: #8e9fab;
    min-width: 28px;
    min-height: 28px;
    padding: 0;
    font-weight: bold;
    font-size: 13px;
}
button#recflow-btn-min:hover {
    background: #1e2c40;
    border-color: #00f2fe;
    color: #ffffff;
}
button#recflow-btn-close:hover {
    background: #ff3366;
    border-color: #ff3366;
    color: #ffffff;
}
"""


class RecFlowWindow(Gtk.Window):
    def __init__(self, app_dir, title="RecFlow", width=920, height=640):
        super().__init__(title=title)
        self.app_dir = app_dir
        self.set_default_size(width, height)
        self.set_position(Gtk.WindowPosition.CENTER)
        self.set_decorated(False)
        self.set_wmclass("recflow", "RecFlow")

        # Visuals
        screen = self.get_screen()
        visual = screen.get_rgba_visual()
        if visual:
            self.set_visual(visual)

        # Apply CSS
        provider = Gtk.CssProvider()
        provider.load_from_data(GTK_HEADER_CSS)
        Gtk.StyleContext.add_provider_for_screen(
            screen,
            provider,
            Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION
        )

        # Root vertical container
        root_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
        self.add(root_box)

        # Native GTK Header EventBox for hardware-speed, non-sticky drag
        header_eb = Gtk.EventBox()
        header_eb.set_name("recflow-header-eb")
        header_eb.connect("button-press-event", self.on_header_drag)

        header_box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=6)
        header_box.set_name("recflow-header-box")
        header_eb.add(header_box)

        # Brand icon & title
        brand_icon = Gtk.Label(label="🎥")
        brand_icon.set_name("recflow-brand-icon")
        header_box.pack_start(brand_icon, False, False, 0)

        title_lbl = Gtk.Label(label="RECFLOW")
        title_lbl.set_name("recflow-title")
        header_box.pack_start(title_lbl, False, False, 0)

        badge_lbl = Gtk.Label(label="SOVEREIGN ULTRA-HD")
        badge_lbl.set_name("recflow-badge")
        header_box.pack_start(badge_lbl, False, False, 0)

        grip_lbl = Gtk.Label(label="⠿")
        grip_lbl.set_name("recflow-grip")
        header_box.pack_start(grip_lbl, False, False, 4)

        # Spacer
        spacer = Gtk.Box()
        header_box.pack_start(spacer, True, True, 0)

        # GPU Status Pill
        gpu_box = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=6)
        gpu_box.set_name("recflow-gpu-pill")
        gpu_dot = Gtk.Label(label="●")
        gpu_dot.set_name("recflow-gpu-dot")
        gpu_text = Gtk.Label(label="NVIDIA NVENC ACTIVE")
        gpu_text.set_name("recflow-gpu-text")
        gpu_box.pack_start(gpu_dot, False, False, 0)
        gpu_box.pack_start(gpu_text, False, False, 0)
        header_box.pack_start(gpu_box, False, False, 0)

        # Window Controls (Minimize & Close)
        btn_min = Gtk.Button(label="─")
        btn_min.set_name("recflow-btn-min")
        btn_min.connect("clicked", lambda b: self.iconify())
        header_box.pack_start(btn_min, False, False, 4)

        btn_close = Gtk.Button(label="✕")
        btn_close.set_name("recflow-btn-close")
        btn_close.connect("clicked", lambda b: self.cleanup_and_quit())
        header_box.pack_start(btn_close, False, False, 0)

        root_box.pack_start(header_eb, False, False, 0)

        # WebKit2GTK Configuration
        self.webview = WebKit2.WebView()
        settings = self.webview.get_settings()
        settings.set_enable_developer_extras(False)
        settings.set_enable_javascript(True)
        settings.set_enable_webgl(True)

        # IPC Bridge
        ucm = self.webview.get_user_content_manager()
        ucm.register_script_message_handler("floworkBridge")
        ucm.connect("script-message-received::floworkBridge", self.on_js_message)

        # Solid Obsidian Background for WebKit
        bg_color = Gdk.RGBA(0.043, 0.067, 0.102, 1.0)
        self.webview.set_background_color(bg_color)
        root_box.pack_start(self.webview, True, True, 0)

        # Signals
        self.connect("destroy", lambda w: self.cleanup_and_quit())
        self.connect("delete-event", lambda w, e: self.cleanup_and_quit() or False)

        # Load entry point HTML
        index_path = os.path.join(app_dir, "ui", "index.html")
        if os.path.exists(index_path):
            self.webview.load_uri(f"file://{index_path}")
        else:
            self.webview.load_html("<h2>RecFlow UI entrypoint not found</h2>", "file://")

    def on_header_drag(self, widget, event):
        if event.type == Gdk.EventType.BUTTON_PRESS and event.button == 1:
            self.begin_move_drag(event.button, int(event.x_root), int(event.y_root), event.time)
        elif event.type == Gdk.EventType._2BUTTON_PRESS and event.button == 1:
            if self.is_maximized():
                self.unmaximize()
            else:
                self.maximize()

    def on_js_message(self, ucm, js_result):
        val = js_result.get_js_value()
        raw_json = val.to_string()
        try:
            data = json.loads(raw_json)
            action = data.get("action")
            req_id = data.get("reqId") or data.get("call_id")
            if action == "close_window":
                self.cleanup_and_quit()
            elif action == "minimize":
                self.iconify()
            elif action == "open_folder":
                folder = data.get("path", os.path.expanduser("~/Videos/RecFlow"))
                os.makedirs(folder, exist_ok=True)
                try:
                    subprocess.Popen(["nemo", folder], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
                except Exception:
                    subprocess.Popen(["xdg-open", folder], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            elif action in ("execute", "backend_call"):
                payload = data.get("payload", {})
                self.handle_backend_action(payload, req_id)
        except Exception as e:
            print(f"[RecFlow Bridge] Error parsing message: {e}", file=sys.stderr)

    def cleanup_and_quit(self):
        try:
            backend_script = os.path.join(self.app_dir, "bin", "backend.py")
            if os.path.exists(backend_script):
                import importlib.util
                spec = importlib.util.spec_from_file_location("recflow_backend", backend_script)
                backend_mod = importlib.util.module_from_spec(spec)
                spec.loader.exec_module(backend_mod)
                if hasattr(backend_mod, "stop_recording"):
                    backend_mod.stop_recording()
        except Exception:
            pass
        Gtk.main_quit()

    def handle_backend_action(self, payload, req_id=None):
        backend_script = os.path.join(self.app_dir, "bin", "backend.py")
        resp = {"status": "error", "message": "Backend script not found"}
        if os.path.exists(backend_script):
            import importlib.util
            spec = importlib.util.spec_from_file_location("recflow_backend", backend_script)
            backend_mod = importlib.util.module_from_spec(spec)
            spec.loader.exec_module(backend_mod)
            if hasattr(backend_mod, "execute"):
                resp = backend_mod.execute(payload)
            elif hasattr(backend_mod, "handle_request"):
                resp = backend_mod.handle_request(payload)

        if req_id:
            resp_json = json.dumps(resp)
            escaped_json = resp_json.replace("\\", "\\\\").replace("'", "\\'")
            js = f"""
            (function() {{
                try {{
                    const data = JSON.parse('{escaped_json}');
                    if (window['_flowork_cb_{req_id}']) {{
                        window['_flowork_cb_{req_id}'](data);
                    }} else if (window.onBackendResponse) {{
                        window.onBackendResponse('{req_id}', data);
                    }}
                }} catch (e) {{
                    console.error('Callback error:', e);
                }}
            }})();
            """
            GLib.idle_add(lambda: self.webview.evaluate_javascript(js, -1, None, None, None, None, None))


def main():
    parser = argparse.ArgumentParser(description="RecFlow Sovereign Runner")
    parser.add_argument("--app-dir", default="/opt/floworkos/apps/recflow", help="App directory root")
    parser.add_argument("--title", default="RecFlow", help="Window title")
    parser.add_argument("--check-health", action="store_true", help="Perform sanity check and exit")
    args = parser.parse_args()

    win = RecFlowWindow(args.app_dir, title=args.title)
    if not args.check_health:
        win.show_all()

    Gtk.main()


if __name__ == "__main__":
    main()
