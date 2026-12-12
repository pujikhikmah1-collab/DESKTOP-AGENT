#!/usr/bin/env python3

from __future__ import annotations

import json
import math
import os
import subprocess
import sys
import threading
import time
from pathlib import Path

os.environ.setdefault("GDK_WAYLAND_WMCLASS", "flowork-cleaner")

import gi

gi.require_version("Gdk", "3.0")
gi.require_version("GdkPixbuf", "2.0")
gi.require_version("Gtk", "3.0")
from gi.repository import Gdk, GdkPixbuf, Gio, GLib, Gtk


APP_ID = "com.floworkos.FCleaner"
APP_NAME = "flowork-cleaner"
CLEANER_PATH = "/opt/floworkos/bin/f-cleaner"
BACKGROUND_NAME = "flowork-power-confirm-background.png"
WINDOW_WIDTH = 1066
WINDOW_HEIGHT = 657

MODES = {
    "one-click": {
        "label": "Full cleanup",
        "argument": "--one-click",
        "scope": (
            "Full cleanup covers Copilot/VS Code data (tokens, chats, and agent sessions), "
            "app caches, Flowork temporary files, screenshots, Trash, clipboard contents, "
            "selected system caches/logs, and an SSD TRIM request. VS Code processes will "
            "be stopped. Deletions are permanent."
        ),
    },
    "copilot": {
        "label": "Copilot and VS Code",
        "argument": "--copilot",
        "scope": (
            "Removes Copilot/VS Code tokens and credentials, chats, agent-session history, "
            "VS Code caches, screenshots, and Trash contents. VS Code processes will be "
            "stopped. Deletions are permanent."
        ),
    },
}

CSS = """
window { background-color: transparent; color: #263846; }
.cleaner-panel { background-color: rgba(238, 247, 250, 0.72); border: 1px solid rgba(255, 255, 255, 0.88); border-radius: 20px; padding: 25px; }
.title { color: #263846; font-size: 27px; font-weight: bold; }
.subtitle { color: #4a606f; font-size: 13px; }
.scope { color: #405766; font-size: 13px; }
.status { color: #355565; font-size: 12px; }
.result { color: #263846; font-size: 14px; font-weight: bold; }
.field { background-color: rgba(255, 255, 255, 0.70); color: #263846; border: 1px solid rgba(255, 255, 255, 0.92); border-radius: 9px; padding: 7px; }
.primary { background-image: none; background-color: #578da1; color: #ffffff; border: 1px solid rgba(255, 255, 255, 0.78); border-radius: 10px; padding: 10px 16px; font-weight: bold; }
.primary:hover { background-color: #477d92; }
.secondary { background-image: none; background-color: rgba(239, 247, 250, 0.78); color: #355565; border: 1px solid rgba(255, 255, 255, 0.90); border-radius: 10px; padding: 10px 16px; }
.secondary:hover { background-color: rgba(255, 255, 255, 0.94); }
.danger { background-image: none; background-color: rgba(172, 74, 62, 0.92); color: #ffffff; border: 1px solid rgba(255, 255, 255, 0.82); border-radius: 10px; padding: 10px 16px; font-weight: bold; }
.danger:hover { background-color: rgba(150, 58, 48, 0.98); }
.image-window-control { background-image: none; background-color: rgba(0, 0, 0, 0); border: none; box-shadow: none; min-width: 22px; min-height: 22px; padding: 0; }
.image-window-control:hover, .image-window-control:focus { background-image: none; background-color: rgba(0, 0, 0, 0); border: none; box-shadow: none; outline: none; }
"""


class CleanerProcessError(RuntimeError):
    pass


def build_command(mode: str, dry_run: bool) -> list[str]:
    if mode not in MODES:
        raise ValueError(f"Unsupported F-Cleaner mode: {mode}")
    command = [CLEANER_PATH, MODES[mode]["argument"]]
    if dry_run:
        command.append("--dry-run")
    command.append("--json")
    return command


def parse_cleaner_output(output: str, mode: str, dry_run: bool) -> dict:
    if mode not in MODES:
        raise ValueError(f"Unsupported F-Cleaner mode: {mode}")
    try:
        result = json.loads(output)
    except json.JSONDecodeError as error:
        raise ValueError(f"F-Cleaner output is not valid JSON: {error}") from error
    if not isinstance(result, dict):
        raise ValueError("F-Cleaner output must be a JSON object.")
    if result.get("status") != "success":
        raise ValueError(f"F-Cleaner reported an unsuccessful status: {result.get('status')!r}")
    expected_mode = "one-click" if mode == "one-click" else "copilot"
    if result.get("mode") != expected_mode or result.get("dry_run") is not dry_run:
        raise ValueError("F-Cleaner returned a mismatched mode or dry-run status.")

    item_count = result.get("items_cleaned")
    if type(item_count) is not int or item_count < 0:
        raise ValueError("F-Cleaner returned an invalid item count.")
    for key in ("disk_freed_mb", "ram_reclaimed_mb"):
        value = result.get(key)
        if type(value) not in (int, float) or not math.isfinite(value) or value < 0:
            raise ValueError(f"F-Cleaner returned an invalid {key} value.")
    return result


def background_path() -> Path:
    candidates = (
        Path("/opt/floworkos/assets") / BACKGROUND_NAME,
        Path(__file__).resolve().parents[3] / "assets" / BACKGROUND_NAME,
    )
    for path in candidates:
        if path.is_file():
            return path
    searched = ", ".join(str(path) for path in candidates)
    raise FileNotFoundError(f"F-Cleaner artwork not found. Checked: {searched}")


def result_summary(result: dict, label: str, dry_run: bool = False) -> str:
    summary = (
        f"{label}: {result['items_cleaned']:,} items; "
        f"{result['disk_freed_mb']:.2f} MB"
    )
    if not dry_run:
        summary += f"; RAM +{result['ram_reclaimed_mb']:.0f} MB"
    return summary + "."


class CleanerWindow:
    def __init__(self, application: Gtk.Application, artwork: Path):
        self.application = application
        self.busy = False
        self.closing = False
        self.progress_source = 0
        self.mode = "one-click"
        self.analysis = None

        provider = Gtk.CssProvider()
        provider.load_from_data(CSS.encode("utf-8"))
        Gtk.StyleContext.add_provider_for_screen(
            Gdk.Screen.get_default(),
            provider,
            Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION,
        )

        self.window = Gtk.ApplicationWindow(application=application)
        self.window.set_title("F-Cleaner")
        self.window.set_default_size(WINDOW_WIDTH, WINDOW_HEIGHT)
        self.window.set_resizable(False)
        self.window.set_decorated(False)
        self.window.set_app_paintable(True)
        self.window.set_position(Gtk.WindowPosition.CENTER)
        screen = self.window.get_screen()
        if screen is not None and screen.get_rgba_visual() is not None:
            self.window.set_visual(screen.get_rgba_visual())
        self.window.connect("delete-event", self.on_delete)
        self.window.connect("key-press-event", self.on_key_press)

        background = GdkPixbuf.Pixbuf.new_from_file_at_scale(
            str(artwork), WINDOW_WIDTH, WINDOW_HEIGHT, True
        )
        self.root = Gtk.Overlay()
        self.root.set_size_request(WINDOW_WIDTH, WINDOW_HEIGHT)
        image = Gtk.Image.new_from_pixbuf(background)
        image.set_halign(Gtk.Align.FILL)
        image.set_valign(Gtk.Align.FILL)
        image.set_hexpand(True)
        image.set_vexpand(True)
        self.root.add(image)

        self.stack = Gtk.Stack()
        self.stack.set_size_request(790, 485)
        self.stack.set_transition_type(Gtk.StackTransitionType.CROSSFADE)
        self.stack.set_transition_duration(180)
        self.stack.set_halign(Gtk.Align.CENTER)
        self.stack.set_valign(Gtk.Align.CENTER)
        self.stack.add_named(self.build_main_page(), "main")
        self.stack.add_named(self.build_confirmation_page(), "confirm")

        close = Gtk.Button.new()
        close.get_style_context().add_class("image-window-control")
        close.set_size_request(22, 22)
        close.set_relief(Gtk.ReliefStyle.NONE)
        close.set_halign(Gtk.Align.START)
        close.set_valign(Gtk.Align.START)
        close.set_margin_start(42)
        close.set_margin_top(37)
        close.connect("clicked", self.close_window)
        self.root.add_overlay(close)

        self.progress = Gtk.ProgressBar()
        self.progress.set_no_show_all(True)
        self.progress.set_show_text(True)
        self.progress.set_margin_start(145)
        self.progress.set_margin_end(145)

        layout = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=8)
        layout.set_halign(Gtk.Align.CENTER)
        layout.set_valign(Gtk.Align.CENTER)
        layout.pack_start(self.stack, True, True, 0)
        layout.pack_start(self.progress, False, False, 0)
        self.root.add_overlay(layout)
        self.window.add(self.root)

        self.window.set_opacity(0.0)
        self.window.show_all()
        self.progress.hide()
        self.animate_in()

    @staticmethod
    def label(text: str, style: str, width: int = 82) -> Gtk.Label:
        label = Gtk.Label(label=text)
        label.set_line_wrap(True)
        label.set_max_width_chars(width)
        label.set_justify(Gtk.Justification.CENTER)
        label.set_xalign(0.5)
        label.get_style_context().add_class(style)
        return label

    def panel(self, spacing: int = 13) -> Gtk.Box:
        panel = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=spacing)
        panel.get_style_context().add_class("cleaner-panel")
        panel.set_halign(Gtk.Align.FILL)
        panel.set_valign(Gtk.Align.FILL)
        return panel

    def build_main_page(self) -> Gtk.Widget:
        panel = self.panel(12)
        panel.pack_start(self.label("F-Cleaner", "title"), False, False, 0)
        panel.pack_start(
            self.label(
                "Analyze first. No cleanup starts when this app opens.",
                "subtitle",
            ),
            False,
            False,
            0,
        )

        self.mode_selector = Gtk.ComboBoxText()
        for mode, details in MODES.items():
            self.mode_selector.append(mode, details["label"])
        self.mode_selector.set_active_id(self.mode)
        self.mode_selector.set_halign(Gtk.Align.CENTER)
        self.mode_selector.set_size_request(310, -1)
        self.mode_selector.get_style_context().add_class("field")
        self.mode_selector.connect("changed", self.on_mode_changed)
        panel.pack_start(self.mode_selector, False, False, 0)

        self.scope_label = self.label(MODES[self.mode]["scope"], "scope", 88)
        panel.pack_start(self.scope_label, True, True, 0)

        self.result_label = self.label(
            "Not analyzed. Select Analyze to estimate candidates. "
            "Dry-run reports totals, not individual file names.",
            "status",
            84,
        )
        panel.pack_start(self.result_label, False, False, 0)
        self.main_status = self.label("Ready.", "status", 84)
        panel.pack_start(self.main_status, False, False, 0)

        buttons = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
        buttons.set_halign(Gtk.Align.CENTER)
        self.analyze_button = Gtk.Button(label="Analyze")
        self.analyze_button.get_style_context().add_class("primary")
        self.analyze_button.connect("clicked", self.on_analyze)
        buttons.pack_start(self.analyze_button, False, False, 0)

        self.prepare_button = Gtk.Button(label="Continue to confirmation")
        self.prepare_button.get_style_context().add_class("secondary")
        self.prepare_button.set_sensitive(False)
        self.prepare_button.connect("clicked", self.on_prepare_confirmation)
        buttons.pack_start(self.prepare_button, False, False, 0)
        panel.pack_start(buttons, False, False, 0)
        return panel

    def build_confirmation_page(self) -> Gtk.Widget:
        panel = self.panel(12)
        panel.pack_start(
            self.label("Confirm permanent cleanup", "title"),
            False,
            False,
            0,
        )
        self.confirm_scope = self.label("", "scope", 88)
        panel.pack_start(self.confirm_scope, True, True, 0)
        self.confirm_estimate = self.label("", "result", 84)
        panel.pack_start(self.confirm_estimate, False, False, 0)
        panel.pack_start(
            self.label(
                "Dry-run figures are aggregate estimates, not a file list. "
                "Targets may change before execution.",
                "status",
                84,
            ),
            False,
            False,
            0,
        )

        self.saved_work = Gtk.CheckButton.new_with_label(
            "I saved my VS Code work; its processes will be stopped."
        )
        self.saved_work.set_halign(Gtk.Align.CENTER)
        panel.pack_start(self.saved_work, False, False, 0)
        self.understand = Gtk.CheckButton.new_with_label(
            "I understand the selected data will be permanently deleted."
        )
        self.understand.set_halign(Gtk.Align.CENTER)
        panel.pack_start(self.understand, False, False, 0)
        self.saved_work.connect("toggled", self.update_confirm_button)
        self.understand.connect("toggled", self.update_confirm_button)

        self.confirm_status = self.label("", "status", 84)
        panel.pack_start(self.confirm_status, False, False, 0)
        buttons = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=10)
        buttons.set_halign(Gtk.Align.CENTER)
        back_button = Gtk.Button(label="Back")
        back_button.get_style_context().add_class("secondary")
        back_button.connect("clicked", self.on_back)
        buttons.pack_start(back_button, False, False, 0)

        self.run_button = Gtk.Button(label="Start cleanup")
        self.run_button.get_style_context().add_class("danger")
        self.run_button.set_sensitive(False)
        self.run_button.connect("clicked", self.on_run_cleanup)
        buttons.pack_start(self.run_button, False, False, 0)
        panel.pack_start(buttons, False, False, 0)
        return panel

    def on_mode_changed(self, selector: Gtk.ComboBoxText) -> None:
        mode = selector.get_active_id()
        if mode not in MODES:
            return
        self.mode = mode
        self.analysis = None
        self.scope_label.set_text(MODES[mode]["scope"])
        self.result_label.set_text(
            "Mode changed. Run a new analysis before starting cleanup."
        )
        self.main_status.set_text("No files have been removed.")
        self.prepare_button.set_sensitive(False)
        self.stack.set_visible_child_name("main")

    def on_analyze(self, _button: Gtk.Button) -> None:
        self.analysis = None
        self.prepare_button.set_sensitive(False)
        self.start_job(dry_run=True)

    def on_prepare_confirmation(self, _button: Gtk.Button) -> None:
        if self.analysis is None or self.analysis["mode"] != self.mode:
            self.main_status.set_text("Analyze this mode again before continuing.")
            return
        self.confirm_scope.set_text(MODES[self.mode]["scope"])
        self.confirm_estimate.set_text(
            result_summary(self.analysis["result"], "Estimated candidates", dry_run=True)
        )
        self.saved_work.set_active(False)
        self.understand.set_active(False)
        self.confirm_status.set_text("A second confirmation is required to continue.")
        self.update_confirm_button()
        self.stack.set_visible_child_name("confirm")

    def on_back(self, _button: Gtk.Button) -> None:
        if not self.busy:
            self.stack.set_visible_child_name("main")

    def update_confirm_button(self, *_args) -> None:
        self.run_button.set_sensitive(
            not self.busy
            and self.analysis is not None
            and self.analysis["mode"] == self.mode
            and self.saved_work.get_active()
            and self.understand.get_active()
        )

    def on_run_cleanup(self, _button: Gtk.Button) -> None:
        if (
            self.analysis is None
            or self.analysis["mode"] != self.mode
            or not self.saved_work.get_active()
            or not self.understand.get_active()
        ):
            self.confirm_status.set_text("Complete both confirmations and analyze again.")
            self.update_confirm_button()
            return
        self.analysis = None
        self.start_job(dry_run=False)

    def start_job(self, dry_run: bool) -> None:
        if self.busy:
            return
        self.busy = True
        mode = self.mode
        command = build_command(mode, dry_run)
        self.set_controls_sensitive(False)
        self.progress.set_text(
            "Analyzing without deleting..." if dry_run else "Cleaning in progress..."
        )
        self.progress.show()
        self.progress.pulse()
        self.progress_source = GLib.timeout_add(120, self.pulse_progress)
        status = "Dry-run active. No data will be changed." if dry_run else (
            "Cleanup is running. Some changes cannot be undone."
        )
        self.main_status.set_text(status)
        self.confirm_status.set_text(status)
        threading.Thread(
            target=self.run_job,
            args=(command, mode, dry_run),
            daemon=True,
        ).start()

    def run_job(self, command: list[str], mode: str, dry_run: bool) -> None:
        try:
            completed = subprocess.run(
                command,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
                encoding="utf-8",
                errors="replace",
                check=False,
            )
            if completed.returncode != 0:
                details = completed.stderr.strip() or completed.stdout.strip()
                raise CleanerProcessError(
                    details or f"F-Cleaner exited with status {completed.returncode}."
                )
            result = parse_cleaner_output(completed.stdout, mode, dry_run)
            GLib.idle_add(self.on_job_complete, mode, dry_run, result, "")
        except (OSError, ValueError, subprocess.SubprocessError, CleanerProcessError) as error:
            GLib.idle_add(self.on_job_complete, mode, dry_run, None, str(error))

    def on_job_complete(self, mode: str, dry_run: bool, result: dict | None, error: str) -> bool:
        self.busy = False
        if self.progress_source:
            GLib.source_remove(self.progress_source)
            self.progress_source = 0
        self.progress.hide()
        self.set_controls_sensitive(True)

        if error:
            message = (
                f"Analysis failed: {error}"
                if dry_run
                else f"Cleanup failed; some changes may already have occurred: {error}"
            )
            target = self.main_status if dry_run else self.confirm_status
            target.set_text(message[:1200])
            if dry_run:
                self.prepare_button.set_sensitive(False)
            else:
                self.run_button.set_sensitive(False)
            return False

        if result is None:
            return False
        if dry_run:
            self.analysis = {"mode": mode, "result": result}
            self.result_label.set_text(
                result_summary(result, "Estimated candidates", dry_run=True)
                + " Dry-run does not delete data."
            )
            self.main_status.set_text(
                "Review the scope above; the engine does not provide file names."
            )
            self.prepare_button.set_sensitive(True)
        else:
            self.analysis = None
            self.stack.set_visible_child_name("main")
            self.result_label.set_text(result_summary(result, "Engine-reported results"))
            self.main_status.set_text(
                "Process finished. Review results; the engine does not report per-file details."
            )
            self.prepare_button.set_sensitive(False)
        return False

    def set_controls_sensitive(self, sensitive: bool) -> None:
        self.mode_selector.set_sensitive(sensitive)
        self.analyze_button.set_sensitive(sensitive)
        if sensitive:
            self.prepare_button.set_sensitive(
                self.analysis is not None and self.analysis["mode"] == self.mode
            )
            self.update_confirm_button()
        else:
            self.prepare_button.set_sensitive(False)
            self.run_button.set_sensitive(False)

    def pulse_progress(self) -> bool:
        if not self.busy:
            return GLib.SOURCE_REMOVE
        self.progress.pulse()
        return GLib.SOURCE_CONTINUE

    def animate_in(self) -> None:
        started = time.monotonic()

        def update() -> bool:
            progress = min((time.monotonic() - started) / 0.22, 1.0)
            self.window.set_opacity(progress)
            return GLib.SOURCE_CONTINUE if progress < 1.0 else GLib.SOURCE_REMOVE

        GLib.timeout_add(16, update)

    def close_window(self, *_args) -> bool:
        if self.busy:
            self.main_status.set_text("Wait for the current process to finish before closing.")
            self.confirm_status.set_text("Wait for the current process to finish before closing.")
            return True
        if self.closing:
            return True
        self.closing = True
        started = time.monotonic()

        def update() -> bool:
            progress = min((time.monotonic() - started) / 0.14, 1.0)
            self.window.set_opacity(1.0 - progress)
            if progress >= 1.0:
                self.application.quit()
                return GLib.SOURCE_REMOVE
            return GLib.SOURCE_CONTINUE

        GLib.timeout_add(16, update)
        return True

    def on_delete(self, _window: Gtk.Window, _event) -> bool:
        return self.close_window()

    def on_key_press(self, _window: Gtk.Window, event: Gdk.EventKey) -> bool:
        if event.keyval == Gdk.KEY_Escape:
            return self.close_window()
        return False


def main() -> int:
    if len(sys.argv) > 1:
        print(
            "F-Cleaner GUI does not accept command-line arguments.",
            file=sys.stderr,
        )
        return 2
    try:
        artwork = background_path()
    except FileNotFoundError as error:
        print(f"flowork-cleaner: {error}", file=sys.stderr)
        return 1

    GLib.set_prgname(APP_NAME)
    application = Gtk.Application(
        application_id=APP_ID,
        flags=Gio.ApplicationFlags.FLAGS_NONE,
    )
    application.connect("activate", lambda app: CleanerWindow(app, artwork))
    return application.run([APP_NAME])


if __name__ == "__main__":
    raise SystemExit(main())
