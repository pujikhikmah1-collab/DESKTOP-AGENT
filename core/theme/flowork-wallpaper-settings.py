#!/usr/bin/env python3
# =============================================================================
# 🚀 Flowork Sovereign OS — Quantum Glass Wallpaper Manager
# Ultra-Modern Frosted Glass Wallpaper Selector with Live Motion Sync
# =============================================================================

import os
import signal
import sys
import json
import time
import shutil
import subprocess
import hashlib
import re
from pathlib import Path
from PIL import Image
import gi
gi.require_version('Gtk', '3.0')
gi.require_version('Gdk', '3.0')
gi.require_version('GdkPixbuf', '2.0')
from gi.repository import Gtk, Gdk, GdkPixbuf, GLib

WALLPAPERS_DIR = os.path.join(os.path.dirname(os.path.realpath(__file__)), "wallpapers")
WALLPAPER_EXTENSIONS = {".jpg", ".jpeg", ".png", ".webp", ".gif", ".svg"}
HIDDEN_CUSTOM_WALLPAPERS = {"flow1_nobg.png"}
NIRI_WALLPAPER_CONFIG = Path.home() / ".config/niri/wallpaper.conf"
NIRI_SWAYBG = "/usr/bin/swaybg"
NIRI_SWAYBG_PID_FILE = "flowork-niri-swaybg.pid"


def is_niri_session(environ=None):
    session_env = os.environ if environ is None else environ
    if session_env.get("NIRI_SOCKET"):
        return True
    return any(
        entry.strip().casefold() == "niri"
        for variable in ("XDG_CURRENT_DESKTOP", "XDG_SESSION_DESKTOP", "DESKTOP_SESSION")
        for entry in session_env.get(variable, "").split(":")
    )


def get_builtin_wallpapers(wallpapers_dir=WALLPAPERS_DIR):
    if not os.path.isdir(wallpapers_dir):
        return []

    wallpapers = []
    for filename in sorted(os.listdir(wallpapers_dir), key=str.casefold):
        if not filename.upper().startswith("FLOWORK_BG_"):
            continue
        path = os.path.join(wallpapers_dir, filename)
        if not os.path.isfile(path) or os.path.splitext(filename)[1].lower() not in WALLPAPER_EXTENSIONS:
            continue
        label = os.path.splitext(filename)[0].replace("-", " ").replace("_", " ").title()
        wallpapers.append((label, path))
    return wallpapers

def xfce_wallpaper_properties(configured_properties, xrandr_output):
    properties = [
        prop.strip()
        for prop in configured_properties
        if prop.strip().endswith("/last-image")
    ]
    if properties:
        return properties

    monitors = re.findall(r"^(\S+)\s+connected(?:\s|$)", xrandr_output, re.MULTILINE)
    return [
        f"/backdrop/screen0/monitor{monitor}/workspace0/last-image"
        for monitor in monitors
    ]


def _sync_xfce_wallpaper(file_path):
    result = subprocess.run(
        ["xfconf-query", "-c", "xfce4-desktop", "-l"],
        capture_output=True,
        text=True,
        check=False,
    )
    configured_properties = result.stdout.splitlines() if result.returncode == 0 else []
    properties = xfce_wallpaper_properties(configured_properties, "")
    if not properties:
        monitors = subprocess.run(
            ["xrandr", "--query"],
            capture_output=True,
            text=True,
            check=True,
        )
        properties = xfce_wallpaper_properties([], monitors.stdout)
    if not properties:
        raise RuntimeError("No connected display found for XFCE wallpaper settings")

    for prop in properties:
        subprocess.run(
            [
                "xfconf-query", "-c", "xfce4-desktop", "-p", prop,
                "--create", "-t", "string", "-s", file_path,
            ],
            check=True,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.PIPE,
            text=True,
        )


def get_all_wallpapers():
    """Returns combined list of user wallpapers and built-in presets."""
    items = []
    seen = set()

    # 1. Custom User Wallpapers from ~/Pictures
    pics_dir = os.path.expanduser("~/Pictures")
    if os.path.isdir(pics_dir):
        for fname in sorted(os.listdir(pics_dir)):
            if fname.casefold() in HIDDEN_CUSTOM_WALLPAPERS:
                continue
            fpath = os.path.join(pics_dir, fname)
            if fpath in seen or not os.path.isfile(fpath):
                continue
            ext = os.path.splitext(fname)[1].lower()
            if ext in [".gif", ".png", ".jpg", ".jpeg", ".svg", ".webp"]:
                clean_name = os.path.splitext(fname)[0].replace("-", " ").replace("_", " ").title()
                prefix = "Animated " if ext == ".gif" else "Custom "
                items.append((f"{prefix}{clean_name} ({fname})", fpath))
                seen.add(fpath)

    # 2. Built-in presets
    for label, path in get_builtin_wallpapers():
        if path not in seen and os.path.exists(path):
            items.append((label, path))
            seen.add(path)

    return items


def write_niri_wallpaper_config(file_path, config_path=NIRI_WALLPAPER_CONFIG):
    wallpaper_path = Path(file_path).expanduser().resolve()
    if not wallpaper_path.is_file():
        raise FileNotFoundError(f"Wallpaper does not exist: {wallpaper_path}")
    if "\n" in str(wallpaper_path) or "\r" in str(wallpaper_path):
        raise ValueError("Wallpaper paths cannot contain newline characters")

    config_path = Path(config_path)
    config_path.parent.mkdir(parents=True, exist_ok=True)
    temporary_path = config_path.with_name(
        f".{config_path.name}.{os.getpid()}.tmp"
    )
    try:
        temporary_path.write_text(
            f"current={wallpaper_path}\n",
            encoding="utf-8",
        )
        os.replace(temporary_path, config_path)
    except OSError:
        try:
            temporary_path.unlink()
        except FileNotFoundError:
            pass
        raise


def _read_niri_wallpaper_config(config_path=NIRI_WALLPAPER_CONFIG):
    try:
        lines = config_path.read_text(encoding="utf-8").splitlines()
    except FileNotFoundError:
        raise FileNotFoundError(f"No Niri wallpaper is configured in {config_path}")
    except OSError as error:
        raise OSError(f"Could not read Niri wallpaper config: {error}") from error

    for line in lines:
        if line.startswith("current="):
            return line.partition("=")[2].strip()
    raise ValueError(f"No current wallpaper is configured in {config_path}")


def _stop_managed_swaybg(pid):
    try:
        pidfd = os.pidfd_open(pid)
    except ProcessLookupError:
        return
    try:
        try:
            executable = os.readlink(f"/proc/{pid}/exe")
        except FileNotFoundError:
            return
        if executable != NIRI_SWAYBG:
            raise RuntimeError(
                f"Refusing to stop unexpected process {pid} while updating wallpaper"
            )
        signal.pidfd_send_signal(pidfd, signal.SIGTERM)
    finally:
        os.close(pidfd)


def _apply_niri_wallpaper(file_path):
    wallpaper_path = Path(file_path).expanduser().resolve()
    if not wallpaper_path.is_file():
        raise FileNotFoundError(f"Wallpaper does not exist: {wallpaper_path}")
    if not os.environ.get("WAYLAND_DISPLAY") or not os.environ.get("XDG_RUNTIME_DIR"):
        raise RuntimeError("Applying a Niri wallpaper requires an active Wayland session")

    pid_file = Path(os.environ["XDG_RUNTIME_DIR"]) / NIRI_SWAYBG_PID_FILE
    previous_pid = None
    if pid_file.exists():
        try:
            previous_pid = int(pid_file.read_text(encoding="ascii").strip())
        except (OSError, ValueError) as error:
            raise RuntimeError(f"Could not read wallpaper renderer state: {error}") from error

    if not os.path.isfile(NIRI_SWAYBG):
        feh = shutil.which("feh")
        if not feh:
            raise RuntimeError("Applying a Niri wallpaper requires swaybg or feh")
        try:
            subprocess.run(
                [feh, "--no-fehbg", "--bg-fill", str(wallpaper_path)],
                check=True,
                stdout=subprocess.DEVNULL,
                stderr=subprocess.PIPE,
                text=True,
            )
        except (OSError, subprocess.SubprocessError) as error:
            detail = (
                error.stderr.strip()
                if isinstance(error, subprocess.CalledProcessError) and error.stderr
                else str(error)
            )
            raise RuntimeError(f"Could not apply Niri wallpaper with feh: {detail}") from error

        apply_wallpaper_file(str(wallpaper_path), restart_service=False, niri_mode=True)
        write_niri_wallpaper_config(wallpaper_path)
        if previous_pid is not None:
            _stop_managed_swaybg(previous_pid)
        pid_file.unlink(missing_ok=True)
        return

    apply_wallpaper_file(str(wallpaper_path), restart_service=False, niri_mode=True)
    write_niri_wallpaper_config(wallpaper_path)

    renderer = subprocess.Popen(
        [NIRI_SWAYBG, "--image", str(wallpaper_path), "--mode", "fill"],
        close_fds=True,
        start_new_session=True,
        stdout=subprocess.DEVNULL,
    )
    time.sleep(0.1)
    if renderer.poll() is not None:
        raise RuntimeError(
            f"Niri wallpaper renderer exited with status {renderer.returncode}"
        )

    temporary_pid_file = pid_file.with_name(
        f".{pid_file.name}.{os.getpid()}.tmp"
    )
    try:
        temporary_pid_file.write_text(f"{renderer.pid}\n", encoding="ascii")
        os.replace(temporary_pid_file, pid_file)
    except OSError:
        renderer.terminate()
        renderer.wait(timeout=2)
        temporary_pid_file.unlink(missing_ok=True)
        raise

    if previous_pid is not None:
        _stop_managed_swaybg(previous_pid)


def apply_wallpaper_file(file_path, restart_service=True, niri_mode=False):
    if not os.path.isfile(file_path):
        return False

    # 1. Update canonical state file
    try:
        with open("/opt/floworkos/theme/current-wallpaper.path", "w") as f:
            f.write(file_path + "\n")
    except Exception:
        pass

    # 2. Update user config file (~/.config/flowork/wallpaper.conf)
    try:
        conf_dir = os.path.expanduser("~/.config/flowork")
        os.makedirs(conf_dir, exist_ok=True)
        conf_file = os.path.join(conf_dir, "wallpaper.conf")
        with open(conf_file, "w") as f:
            f.write(f"current={file_path}\n")
    except Exception:
        pass

    # 3. Update SHM file for zero-latency detection (<1ms)
    try:
        shm_data = {
            "path": file_path,
            "timestamp": time.time(),
            "applied_by": "flowork-wallpaper-settings"
        }
        with open("/dev/shm/flowork-wallpaper.json", "w") as f:
            json.dump(shm_data, f)
    except Exception:
        pass

    # 4. Update motion-config.json
    config_file = "/opt/floworkos/theme/motion-config.json"
    try:
        data = {}
        if os.path.exists(config_file):
            with open(config_file, "r") as f:
                data = json.load(f)
        data["wallpaper"] = file_path
        data["wallpaper_image"] = file_path
        with open(config_file, "w") as f:
            json.dump(data, f, indent=2)
    except Exception:
        pass

    if niri_mode:
        return True

    # 5. Sync to GNOME/XFCE
    try:
        from gi.repository import Gio
        settings = Gio.Settings.new("org.gnome.desktop.background")
        settings.set_string("picture-uri", f"file://{file_path}")
        settings.set_string("picture-uri-dark", f"file://{file_path}")
    except Exception:
        pass

    try:
        _sync_xfce_wallpaper(file_path)
    except (OSError, subprocess.SubprocessError, RuntimeError) as e:
        detail = e.stderr.strip() if isinstance(e, subprocess.CalledProcessError) and e.stderr else str(e)
        print(f"Warning: Could not persist XFCE wallpaper: {detail}", file=sys.stderr)

    # 6. Paint immediately to X11 root window as fallback
    target = file_path
    if file_path.lower().endswith(".svg"):
        cache_png = f"/run/user/{os.getuid()}/flowork_wallpaper_rendered.png"
        try:
            subprocess.run(["rsvg-convert", "-w", "1920", "-h", "1080", file_path, "-o", cache_png], check=True)
            if os.path.exists(cache_png):
                target = cache_png
        except Exception:
            pass
    elif file_path.lower().endswith(".gif"):
        cache_png = f"/run/user/{os.getuid()}/flowork_wallpaper_rendered.png"
        try:
            with Image.open(file_path) as im:
                im.seek(0)
                im.convert("RGB").save(cache_png)
            if os.path.exists(cache_png):
                target = cache_png
        except Exception:
            pass

    try:
        subprocess.run(
            ["feh", "--bg-fill", target],
            check=True,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.PIPE,
            text=True,
        )
    except (OSError, subprocess.SubprocessError) as e:
        detail = e.stderr.strip() if isinstance(e, subprocess.CalledProcessError) and e.stderr else str(e)
        print(f"Warning: Could not persist wallpaper with feh: {detail}", file=sys.stderr)

    if restart_service:
        # 7. Restart flowork-motion-ambient service to cycle animation seamlessly
        try:
            subprocess.run(["systemctl", "--user", "restart", "flowork-motion-ambient.service"], check=False)
        except Exception:
            pass

    return True

class WallpaperManagerWindow(Gtk.Window):
    def __init__(self, niri_mode=False):
        self.niri_mode = niri_mode
        title = "Niri Wallpaper Manager" if niri_mode else "Flowork Wallpaper Manager"
        super().__init__(title=title)
        self.set_default_size(880, 620)
        self.set_position(Gtk.WindowPosition.CENTER)

        # Frosted glass CSS
        css = b'''
        window {
            background-color: rgba(8, 14, 24, 0.94);
            color: #f1f5f9;
        }
        .header-title {
            font-family: 'JetBrains Mono', monospace;
            font-size: 18px;
            font-weight: 800;
            color: #00f2fe;
            letter-spacing: 1px;
        }
        .header-sub {
            font-family: 'Inter', system-ui, sans-serif;
            font-size: 12px;
            color: #64748b;
        }
        .wallpaper-card {
            background: rgba(15, 23, 42, 0.7);
            border: 2px solid rgba(255, 255, 255, 0.08);
            border-radius: 12px;
            padding: 8px;
            transition: all 200ms ease;
        }
        .wallpaper-card:hover {
            border-color: rgba(0, 242, 254, 0.6);
            background: rgba(15, 23, 42, 0.95);
        }
        .wallpaper-card.active {
            border-color: #00f2fe;
            background: rgba(0, 242, 254, 0.15);
            box-shadow: 0 0 20px rgba(0, 242, 254, 0.4);
        }
        .wallpaper-title {
            color: #e2e8f0;
            font-family: 'Inter', system-ui, sans-serif;
            font-size: 12px;
            font-weight: 600;
            margin-top: 6px;
        }
        .action-btn {
            background: linear-gradient(180deg, rgba(0, 242, 254, 0.25) 0%, rgba(13, 22, 38, 0.8) 100%);
            border: 1px solid #00f2fe;
            border-radius: 10px;
            color: #ffffff;
            font-family: 'JetBrains Mono', monospace;
            font-size: 12px;
            font-weight: 700;
            padding: 8px 16px;
        }
        .action-btn:hover {
            background: #00f2fe;
            color: #030712;
            box-shadow: 0 0 16px rgba(0, 242, 254, 0.6);
        }
        '''
        provider = Gtk.CssProvider()
        provider.load_from_data(css)
        Gtk.StyleContext.add_provider_for_screen(
            Gdk.Screen.get_default(),
            provider,
            Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION
        )

        main_box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=14)
        main_box.set_margin_left(16)
        main_box.set_margin_right(16)
        main_box.set_margin_top(16)
        main_box.set_margin_bottom(16)
        self.add(main_box)

        # Header Bar
        header = Gtk.Box(orientation=Gtk.Orientation.HORIZONTAL, spacing=12)
        vbox_titles = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=2)
        title_lbl = Gtk.Label(label="[ 🖼️ ]  FLOWORK WALLPAPER MANAGER")
        title_lbl.set_xalign(0)
        title_lbl.get_style_context().add_class('header-title')
        sub_lbl = Gtk.Label(label="Click any wallpaper to apply live • Supports Animated GIF & High-Res Vector")
        sub_lbl.set_xalign(0)
        sub_lbl.get_style_context().add_class('header-sub')
        vbox_titles.pack_start(title_lbl, False, False, 0)
        vbox_titles.pack_start(sub_lbl, False, False, 0)
        header.pack_start(vbox_titles, True, True, 0)

        # Custom Browse Button
        browse_btn = Gtk.Button(label="+ Choose Image / GIF ...")
        browse_btn.get_style_context().add_class('action-btn')
        browse_btn.connect("clicked", self._on_browse_clicked)
        header.pack_end(browse_btn, False, False, 0)

        main_box.pack_start(header, False, False, 0)

        # Scrolled Grid
        scroller = Gtk.ScrolledWindow()
        scroller.set_policy(Gtk.PolicyType.NEVER, Gtk.PolicyType.AUTOMATIC)
        main_box.pack_start(scroller, True, True, 0)

        self.grid = Gtk.Grid()
        self.grid.set_column_spacing(14)
        self.grid.set_row_spacing(14)
        self.grid.set_halign(Gtk.Align.CENTER)
        scroller.add(self.grid)

        self.cards = {}
        self._populate_grid()

        self.connect("destroy", Gtk.main_quit)

    def _get_active_wallpaper(self):
        if self.niri_mode and NIRI_WALLPAPER_CONFIG.exists():
            try:
                for line in NIRI_WALLPAPER_CONFIG.read_text().splitlines():
                    if line.startswith("current="):
                        return line.partition("=")[2].strip()
            except OSError as error:
                print(
                    f"Warning: Could not read Niri wallpaper config: {error}",
                    file=sys.stderr,
                )

        # 1. Check user config file first
        conf_file = os.path.expanduser("~/.config/flowork/wallpaper.conf")
        if os.path.exists(conf_file):
            try:
                with open(conf_file, "r") as f:
                    for line in f:
                        if line.startswith("current="):
                            return line.strip().split("=", 1)[1]
            except Exception:
                pass

        # 2. Check canonical path
        if os.path.exists("/opt/floworkos/theme/current-wallpaper.path"):
            try:
                with open("/opt/floworkos/theme/current-wallpaper.path", "r") as f:
                    return f.read().strip()
            except Exception:
                pass

        return ""

    def _populate_grid(self):
        current_wp = self._get_active_wallpaper()
        all_wallpapers = get_all_wallpapers()

        col = 0
        row = 0
        for name, path in all_wallpapers:
            card = self._create_card(name, path)
            self.cards[path] = card
            if os.path.abspath(path) == os.path.abspath(current_wp):
                card.get_style_context().add_class('active')
            self.grid.attach(card, col, row, 1, 1)
            col += 1
            if col >= 3:
                col = 0
                row += 1

    def _create_card(self, name, path):
        btn = Gtk.Button()
        btn.get_style_context().add_class('wallpaper-card')
        btn.connect("clicked", lambda w, p=path: self._on_select(p))

        vbox = Gtk.Box(orientation=Gtk.Orientation.VERTICAL, spacing=4)
        btn.add(vbox)

        # Thumbnail creation
        thumb_path = path
        if path.lower().endswith(".svg"):
            cache_thumb = f"/tmp/thumb_{abs(hash(path))}.png"
            if not os.path.exists(cache_thumb):
                try:
                    subprocess.run(["rsvg-convert", "-w", "240", "-h", "135", path, "-o", cache_thumb], check=True)
                except Exception:
                    pass
            if os.path.exists(cache_thumb):
                thumb_path = cache_thumb
        elif path.lower().endswith(".gif"):
            h = hashlib.md5(path.encode()).hexdigest()[:12]
            cache_thumb = f"/tmp/thumb_{h}.png"
            if not os.path.exists(cache_thumb):
                try:
                    with Image.open(path) as im:
                        im.seek(0)
                        im.convert("RGB").save(cache_thumb)
                except Exception:
                    pass
            if os.path.exists(cache_thumb):
                thumb_path = cache_thumb

        try:
            pixbuf = GdkPixbuf.Pixbuf.new_from_file_at_scale(thumb_path, 240, 135, False)
            img = Gtk.Image.new_from_pixbuf(pixbuf)
        except Exception:
            img = Gtk.Image.new_from_icon_name("preferences-desktop-wallpaper", Gtk.IconSize.DIALOG)

        vbox.pack_start(img, False, False, 0)

        lbl = Gtk.Label(label=name)
        lbl.get_style_context().add_class('wallpaper-title')
        vbox.pack_start(lbl, False, False, 0)

        return btn

    def _apply_selected_wallpaper(self, path):
        if self.niri_mode:
            try:
                _apply_niri_wallpaper(path)
            except (OSError, RuntimeError, ValueError) as error:
                dialog = Gtk.MessageDialog(
                    transient_for=self,
                    flags=Gtk.DialogFlags.MODAL,
                    message_type=Gtk.MessageType.ERROR,
                    buttons=Gtk.ButtonsType.CLOSE,
                    text="Could not update Niri wallpaper",
                )
                dialog.format_secondary_text(str(error))
                dialog.run()
                dialog.destroy()
                return False
            return True
        return apply_wallpaper_file(path)

    def _on_select(self, path):
        if not self._apply_selected_wallpaper(path):
            return
        for p, card in self.cards.items():
            if os.path.abspath(p) == os.path.abspath(path):
                card.get_style_context().add_class('active')
            else:
                card.get_style_context().remove_class('active')

    def _on_browse_clicked(self, widget):
        dialog = Gtk.FileChooserDialog(
            title="Select Custom Wallpaper or Animation",
            parent=self,
            action=Gtk.FileChooserAction.OPEN
        )
        dialog.add_buttons(
            Gtk.STOCK_CANCEL, Gtk.ResponseType.CANCEL,
            Gtk.STOCK_OPEN, Gtk.ResponseType.OK
        )

        pictures_dir = os.path.expanduser("~/Pictures")
        if os.path.isdir(pictures_dir):
            dialog.set_current_folder(pictures_dir)

        filter_img = Gtk.FileFilter()
        filter_img.set_name("All Supported Media (*.gif, *.png, *.jpg, *.jpeg, *.svg, *.webp)")
        filter_img.add_pattern("*.gif")
        filter_img.add_pattern("*.png")
        filter_img.add_pattern("*.jpg")
        filter_img.add_pattern("*.jpeg")
        filter_img.add_pattern("*.svg")
        filter_img.add_pattern("*.webp")
        dialog.add_filter(filter_img)

        response = dialog.run()
        if response == Gtk.ResponseType.OK:
            chosen = dialog.get_filename()
            dialog.destroy()
            if chosen and os.path.isfile(chosen):
                if not self._apply_selected_wallpaper(chosen):
                    return
                # If not in cards, add it and reload grid
                if chosen not in self.cards:
                    # Rebuild grid
                    for child in self.grid.get_children():
                        self.grid.remove(child)
                    self.cards.clear()
                    self._populate_grid()
                    self.show_all()
                else:
                    for p, card in self.cards.items():
                        if os.path.abspath(p) == os.path.abspath(chosen):
                            card.get_style_context().add_class('active')
                        else:
                            card.get_style_context().remove_class('active')
        else:
            dialog.destroy()

def main():
    if len(sys.argv) > 1:
        if sys.argv[1] == "--niri-apply" and len(sys.argv) == 3:
            try:
                _apply_niri_wallpaper(sys.argv[2])
            except (OSError, RuntimeError, ValueError) as error:
                print(f"Unable to apply Niri wallpaper: {error}", file=sys.stderr)
                return 1
            return 0
        if sys.argv[1] == "--niri-apply-current" and len(sys.argv) == 2:
            try:
                _apply_niri_wallpaper(_read_niri_wallpaper_config())
            except (OSError, RuntimeError, ValueError) as error:
                print(f"Unable to apply Niri wallpaper: {error}", file=sys.stderr)
                return 1
            return 0
        if len(sys.argv) != 3 or sys.argv[1] != "--apply":
            print(
                f"Usage: {sys.argv[0]} [--niri-apply WALLPAPER_PATH | "
                "--niri-apply-current | --apply WALLPAPER_PATH]",
                file=sys.stderr,
            )
            return 2
        if is_niri_session():
            try:
                _apply_niri_wallpaper(sys.argv[2])
            except (OSError, RuntimeError, ValueError) as error:
                print(f"Unable to apply Niri wallpaper: {error}", file=sys.stderr)
                return 1
            return 0
        if not apply_wallpaper_file(sys.argv[2], restart_service=False):
            print(f"Unable to apply wallpaper: {sys.argv[2]}", file=sys.stderr)
            return 1
        return 0

    print(
        f"Usage: {sys.argv[0]} --niri-apply WALLPAPER_PATH | "
        "--niri-apply-current | --apply WALLPAPER_PATH",
        file=sys.stderr,
    )
    return 2

if __name__ == '__main__':
    sys.exit(main())
