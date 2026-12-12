#!/usr/bin/env python3
# floworkos.com - Flowork Title Generator (Sovereign Linux AI OS)
"""Desktop and command-line launcher for the compiled title generator."""

import importlib.util
import queue
import re
import subprocess
import sys
import threading
from pathlib import Path

from tkinter import messagebox, ttk
import tkinter as tk

XDG_USER_DIR = "/usr/bin/xdg-user-dir"
XDG_OPEN = "/usr/bin/xdg-open"


def load_engine():
    module_path = Path(__file__).resolve().with_name("title_generator.so")
    if not module_path.is_file():
        raise FileNotFoundError(f"Title Generator engine is missing: {module_path}")

    spec = importlib.util.spec_from_file_location("title_generator", module_path)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"Could not load Title Generator engine: {module_path}")

    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    try:
        spec.loader.exec_module(module)
    except Exception:
        sys.modules.pop(spec.name, None)
        raise
    return module


def show_message(kind, title, message):
    root = None
    try:
        root = tk.Tk()
        root.withdraw()
        if kind == "warning":
            messagebox.showwarning(title, message, parent=root)
        else:
            messagebox.showerror(title, message, parent=root)
    except tk.TclError as error:
        print(f"{title}: {message} (GUI dialog unavailable: {error})", file=sys.stderr)
    finally:
        if root is not None:
            root.destroy()


def resolve_music_dir():
    home_music = Path.home() / "Music"
    if Path(XDG_USER_DIR).is_file():
        try:
            result = subprocess.run(
                [XDG_USER_DIR, "MUSIC"],
                capture_output=True,
                text=True,
                timeout=3,
                check=False,
            )
            candidate = result.stdout.strip()
            if result.returncode == 0 and candidate and Path(candidate).is_absolute():
                music_dir = Path(candidate)
                music_dir.mkdir(parents=True, exist_ok=True)
                return music_dir
        except (OSError, subprocess.SubprocessError):
            pass

    home_music.mkdir(parents=True, exist_ok=True)
    return home_music


def unique_output_path(music_dir, title):
    audio_path = Path(title).expanduser()
    stem = audio_path.stem if audio_path.is_file() else title
    slug = re.sub(r"[^A-Za-z0-9._-]+", "_", stem.strip()).strip("._-")[:64]
    slug = slug or "judul"
    base = music_dir / f"{slug}_viral_titles.txt"
    if not base.exists():
        return base

    for index in range(2, 1000):
        candidate = music_dir / f"{slug}_viral_titles_{index}.txt"
        if not candidate.exists():
            return candidate
    raise FileExistsError(f"Could not allocate a title output for {slug}.")


def open_output_folder(folder):
    if not Path(XDG_OPEN).is_file():
        return False, f"Folder opener is missing: {XDG_OPEN}"
    try:
        result = subprocess.run(
            [XDG_OPEN, str(folder)],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.PIPE,
            timeout=10,
            check=False,
        )
    except subprocess.TimeoutExpired:
        return False, "Timed out while opening the Music folder."
    except OSError as error:
        return False, f"Could not open the Music folder: {error}"

    if result.returncode != 0:
        detail = result.stderr.decode("utf-8", "replace").strip()
        return False, detail or f"Folder opener exited with status {result.returncode}."
    return True, ""


def generate_and_save(engine, keyword, count):
    titles = engine.generate_title_bundle(keyword, count=count)
    if not titles:
        raise RuntimeError("Title Generator tidak menghasilkan rekomendasi.")

    music_dir = resolve_music_dir()
    output_path = unique_output_path(music_dir, keyword)
    saved_path = Path(
        engine.export_bundle_to_file(keyword, titles, target_path=str(output_path))
    )
    if not saved_path.is_file():
        raise RuntimeError(f"Title Generator did not create its output file: {saved_path}")
    return titles, saved_path


def run_gui(engine):
    class TitleGeneratorApp:
        def __init__(self, root):
            self.root = root
            self.result_queue = queue.Queue()
            self.busy = False
            self.saved_path = None
            self.selected_title = tk.StringVar(value="")

            root.title("Flowork Title Generator")
            sw = root.winfo_screenwidth()
            sh = root.winfo_screenheight()
            win_w = min(1060, max(840, sw - 100))
            win_h = min(680, max(520, sh - 140))
            root.geometry(f"{win_w}x{win_h}")
            root.minsize(800, 480)
            root.configure(background="#0b1115")

            style = ttk.Style(root)
            style.theme_use("clam")
            style.configure("TFrame", background="#0b1115")
            style.configure(
                "TLabel",
                background="#0b1115",
                foreground="#e8f1f3",
                font=("Sans", 10),
            )
            style.configure(
                "Subheader.TLabel",
                background="#0b1115",
                foreground="#55e4d1",
                font=("Sans", 9, "bold"),
            )
            style.configure(
                "Header.TLabel",
                foreground="#55e4d1",
                font=("Sans", 22, "bold"),
            )
            style.configure(
                "Hint.TLabel",
                foreground="#9caeb5",
                font=("Sans", 10),
            )
            style.configure(
                "TButton",
                padding=(14, 8),
                font=("Sans", 10, "bold"),
            )
            style.configure(
                "TLabelframe",
                background="#111c22",
                foreground="#55e4d1",
                borderwidth=1,
            )
            style.configure(
                "TLabelframe.Label",
                background="#111c22",
                foreground="#55e4d1",
                font=("Sans", 9, "bold"),
            )
            style.configure(
                "Treeview",
                background="#111c22",
                fieldbackground="#111c22",
                foreground="#e8f1f3",
                rowheight=34,
                borderwidth=0,
                font=("Sans", 10),
            )
            style.configure(
                "Treeview.Heading",
                background="#1a2a31",
                foreground="#55e4d1",
                font=("Sans", 9, "bold"),
                padding=(8, 8),
            )
            style.map(
                "Treeview",
                background=[("selected", "#225e5a")],
                foreground=[("selected", "#ffffff")],
            )

            self.keyword = tk.StringVar()
            self.count = tk.StringVar(value="10")
            self.status = tk.StringVar(
                value="Masukkan kata kunci, tentukan jumlah, lalu buat variasi judul."
            )
            self.output_label = tk.StringVar(value="Hasil otomatis disimpan di folder Musik.")

            page = ttk.Frame(root, padding=24)
            page.pack(fill="both", expand=True)

            ttk.Label(page, text="TITLE GENERATOR", style="Header.TLabel").pack(anchor="w")
            ttk.Label(
                page,
                text="Buat variasi judul video, lihat hasilnya, lalu generate lagi sampai cocok.",
                style="Hint.TLabel",
            ).pack(anchor="w", pady=(4, 18))

            input_panel = ttk.LabelFrame(page, text="KATA KUNCI", padding=14)
            input_panel.pack(fill="x", pady=(0, 14))
            input_panel.columnconfigure(0, weight=1)
            ttk.Label(
                input_panel,
                text="Kata kunci, judul lagu, nama artis, atau path file audio",
            ).grid(row=0, column=0, sticky="w", pady=(0, 7))
            self.keyword_entry = ttk.Entry(input_panel, textvariable=self.keyword)
            self.keyword_entry.grid(row=1, column=0, sticky="ew", padx=(0, 14))

            controls = ttk.Frame(input_panel)
            controls.grid(row=1, column=1, sticky="e")
            ttk.Label(controls, text="Jumlah hasil").pack(side="left", padx=(0, 8))
            self.count_box = ttk.Spinbox(
                controls,
                from_=1,
                to=50,
                increment=1,
                width=5,
                textvariable=self.count,
                justify="center",
            )
            self.count_box.pack(side="left", padx=(0, 14))
            self.generate_button = ttk.Button(
                controls,
                text="Generate Judul",
                command=self.generate,
            )
            self.generate_button.pack(side="left")

            results_panel = ttk.LabelFrame(page, text="HASIL REKOMENDASI", padding=10)
            # Bottom elements packed first with side="bottom" so they are NEVER pushed off-screen
            self.output_label_widget = ttk.Label(
                page,
                textvariable=self.output_label,
                style="Hint.TLabel",
            )
            self.output_label_widget.pack(side="bottom", anchor="w", pady=(2, 0), fill="x")

            actions = ttk.Frame(page)
            actions.pack(side="bottom", fill="x", pady=(6, 4))
            self.copy_button = ttk.Button(
                actions,
                text="Salin Judul (Ctrl+C)",
                command=self.copy_selected,
                state="disabled",
            )
            self.copy_button.pack(side="left")

            self.copy_all_button = ttk.Button(
                actions,
                text="Salin Semua Judul",
                command=self.copy_all,
                state="disabled",
            )
            self.copy_all_button.pack(side="left", padx=(8, 0))

            self.folder_button = ttk.Button(
                actions,
                text="Buka Folder Musik",
                command=self.open_folder,
                state="disabled",
            )
            self.folder_button.pack(side="left", padx=(8, 0))

            ttk.Label(actions, textvariable=self.status, style="Hint.TLabel").pack(
                side="right",
                fill="x",
                expand=True,
                padx=(12, 0),
            )

            # Quick selected title bar (read-only or selectable text entry for easy mouse copy)
            selected_bar = ttk.Frame(page)
            selected_bar.pack(side="bottom", fill="x", pady=(4, 6))

            ttk.Label(
                selected_bar,
                text="JUDUL TERPILIH:",
                style="Subheader.TLabel",
            ).pack(side="left", padx=(0, 8))

            self.selected_entry = tk.Entry(
                selected_bar,
                textvariable=self.selected_title,
                font=("Sans", 10),
                bg="#111c22",
                fg="#55e4d1",
                insertbackground="#55e4d1",
                relief="flat",
                highlightthickness=1,
                highlightbackground="#24323c",
                highlightcolor="#55e4d1",
            )
            self.selected_entry.pack(side="left", fill="x", expand=True, padx=(0, 6), ipady=3)
            self.selected_entry.bind(
                "<FocusIn>",
                lambda _e: self.selected_entry.select_range(0, "end"),
            )

            self.quick_copy_btn = ttk.Button(
                selected_bar,
                text="Salin",
                width=6,
                command=self.copy_selected,
            )
            self.quick_copy_btn.pack(side="right")

            # Results treeview packed to fill remaining space
            results_panel = ttk.LabelFrame(
                page,
                text="HASIL REKOMENDASI (Klik / Dobel Klik / Ctrl+C / Klik Kanan untuk Salin)",
                padding=10,
            )
            results_panel.pack(side="top", fill="both", expand=True)
            results_panel.columnconfigure(0, weight=1)
            results_panel.rowconfigure(0, weight=1)

            self.results = ttk.Treeview(
                results_panel,
                columns=("number", "title", "vibe"),
                show="headings",
                selectmode="browse",
            )
            self.results.heading("number", text="#")
            self.results.heading("title", text="JUDUL")
            self.results.heading("vibe", text="VIBE")
            self.results.column("number", width=48, minwidth=48, stretch=False, anchor="center")
            self.results.column("title", width=620, minwidth=300, stretch=True)
            self.results.column("vibe", width=200, minwidth=140, stretch=False)
            self.results.grid(row=0, column=0, sticky="nsew")

            scrollbar = ttk.Scrollbar(
                results_panel,
                orient="vertical",
                command=self.results.yview,
            )
            scrollbar.grid(row=0, column=1, sticky="ns")
            self.results.configure(yscrollcommand=scrollbar.set)

            # Context Menu for Right-Click
            self.context_menu = tk.Menu(
                self.root,
                tearoff=0,
                bg="#141c22",
                fg="#e8f1f3",
                activebackground="#225e5a",
                activeforeground="#55e4d1",
                font=("Sans", 10),
            )
            self.context_menu.add_command(
                label="Salin Judul (Ctrl+C)",
                command=self.copy_selected,
            )
            self.context_menu.add_command(
                label="Salin Semua Judul",
                command=self.copy_all,
            )
            self.context_menu.add_separator()
            self.context_menu.add_command(
                label="Salin Judul + Vibe",
                command=self.copy_with_vibe,
            )

            def on_right_click(event):
                item = self.results.identify_row(event.y)
                if item:
                    self.results.selection_set(item)
                    self.results.focus(item)
                    self.on_selection(None)
                    try:
                        self.context_menu.tk_popup(event.x_root, event.y_root)
                    finally:
                        self.context_menu.grab_release()

            self.results.bind("<Button-3>", on_right_click)

            # Bindings for selection, double click, enter, and shortcuts
            self.results.bind("<<TreeviewSelect>>", self.on_selection)
            self.results.bind("<Double-1>", lambda _event: self.copy_selected())
            self.results.bind("<Return>", lambda _event: self.copy_selected())
            self.results.bind("<Control-c>", lambda _event: self.copy_selected())
            self.results.bind("<Control-C>", lambda _event: self.copy_selected())
            self.root.bind("<Control-c>", lambda _event: self.copy_selected())
            self.root.bind("<Control-C>", lambda _event: self.copy_selected())

            self.keyword_entry.bind("<Return>", lambda _event: self.generate())
            self.keyword_entry.focus_set()

        def set_busy(self, busy):
            self.busy = busy
            state = "disabled" if busy else "normal"
            self.keyword_entry.configure(state=state)
            self.count_box.configure(state=state)
            self.generate_button.configure(
                state=state,
                text="Generating..." if busy else (
                    "Generate Lagi" if self.saved_path else "Generate Judul"
                ),
            )
            if busy:
                self.copy_button.configure(state="disabled")
                self.copy_all_button.configure(state="disabled")
                self.folder_button.configure(state="disabled")
                self.quick_copy_btn.configure(state="disabled")
            else:
                has_items = bool(self.results.get_children())
                self.copy_button.configure(
                    state="normal" if has_items and self.results.selection() else "disabled"
                )
                self.copy_all_button.configure(state="normal" if has_items else "disabled")
                self.folder_button.configure(state="normal" if self.saved_path else "disabled")
                self.quick_copy_btn.configure(
                    state="normal" if has_items and self.selected_title.get() else "disabled"
                )

        def generate(self):
            if self.busy:
                return
            keyword = self.keyword.get().strip()
            if not keyword:
                messagebox.showwarning(
                    "Kata kunci belum diisi",
                    "Masukkan kata kunci, judul lagu, atau nama artis.",
                    parent=self.root,
                )
                self.keyword_entry.focus_set()
                return
            try:
                count = int(self.count.get())
            except ValueError:
                messagebox.showwarning(
                    "Jumlah tidak valid",
                    "Masukkan jumlah hasil antara 1 sampai 50.",
                    parent=self.root,
                )
                self.count_box.focus_set()
                return
            if not 1 <= count <= 50:
                messagebox.showwarning(
                    "Jumlah di luar batas",
                    "Jumlah hasil harus antara 1 sampai 50.",
                    parent=self.root,
                )
                self.count_box.focus_set()
                return

            self.set_busy(True)
            self.status.set(f"Membuat {count} variasi untuk “{keyword}”…")
            threading.Thread(
                target=self.generate_worker,
                args=(keyword, count),
                daemon=True,
            ).start()
            self.root.after(100, self.check_result)

        def generate_worker(self, keyword, count):
            try:
                self.result_queue.put((True, generate_and_save(engine, keyword, count)))
            except Exception as error:
                self.result_queue.put((False, str(error)))

        def check_result(self):
            try:
                succeeded, result = self.result_queue.get_nowait()
            except queue.Empty:
                self.root.after(100, self.check_result)
                return

            if not succeeded:
                self.set_busy(False)
                self.status.set("Generate gagal.")
                messagebox.showerror("Title Generator gagal", result, parent=self.root)
                return

            titles, self.saved_path = result
            existing_items = self.results.get_children()
            if existing_items:
                self.results.delete(*existing_items)
            for index, item in enumerate(titles, start=1):
                self.results.insert(
                    "",
                    "end",
                    iid=str(index),
                    values=(index, item.get("title", ""), item.get("vibe", "")),
                )
            if titles:
                self.results.selection_set("1")
                self.results.focus("1")
                self.on_selection(None)
            self.set_busy(False)
            self.copy_button.configure(state="normal" if titles else "disabled")
            self.copy_all_button.configure(state="normal" if titles else "disabled")
            self.folder_button.configure(state="normal" if self.saved_path else "disabled")
            self.quick_copy_btn.configure(state="normal" if titles else "disabled")
            self.status.set(f"{len(titles)} judul siap. Klik / Dobel klik / Ctrl+C untuk salin.")
            self.output_label.set(f"Disimpan: {self.saved_path}")

        def copy_to_clipboard(self, text, feedback_label="Judul"):
            if not text:
                return
            # Tkinter clipboard
            try:
                self.root.clipboard_clear()
                self.root.clipboard_append(text)
                self.root.update()
            except Exception:
                pass
            # Persistent X11 clipboard via xclip
            try:
                subprocess.run(
                    ["xclip", "-selection", "clipboard"],
                    input=text.encode("utf-8"),
                    check=False,
                    timeout=1,
                )
                subprocess.run(
                    ["xclip", "-selection", "primary"],
                    input=text.encode("utf-8"),
                    check=False,
                    timeout=1,
                )
            except Exception:
                pass

            preview = text.strip().split("\n")[0]
            if len(preview) > 40:
                preview = preview[:40] + "..."
            if "\n" in text.strip():
                lines_count = len(text.strip().splitlines())
                self.status.set(f"Tersalin ✓: {lines_count} judul ke clipboard.")
            else:
                self.status.set(f"Tersalin ✓: \"{preview}\"")

        def copy_selected(self):
            selection = self.results.selection()
            text = ""
            if selection:
                values = self.results.item(selection[0], "values")
                if len(values) > 1:
                    text = str(values[1])
            if not text:
                text = self.selected_title.get().strip()
            if not text:
                return
            self.copy_to_clipboard(text, feedback_label="Judul")
            orig = self.copy_button.cget("text")
            self.copy_button.configure(text="Tersalin ✓")
            self.quick_copy_btn.configure(text="✓")
            self.root.after(1400, lambda: self.copy_button.configure(text="Salin Judul (Ctrl+C)"))
            self.root.after(1400, lambda: self.quick_copy_btn.configure(text="Salin"))

        def copy_all(self):
            items = self.results.get_children()
            if not items:
                return
            titles = []
            for item in items:
                vals = self.results.item(item, "values")
                if len(vals) > 1:
                    titles.append(str(vals[1]))
            if not titles:
                return
            text = "\n".join(titles)
            self.copy_to_clipboard(text, feedback_label="Semua Judul")
            orig = self.copy_all_button.cget("text")
            self.copy_all_button.configure(text=f"Tersalin ✓ ({len(titles)})")
            self.root.after(1400, lambda: self.copy_all_button.configure(text="Salin Semua Judul"))

        def copy_with_vibe(self):
            selection = self.results.selection()
            if not selection:
                return
            vals = self.results.item(selection[0], "values")
            if len(vals) >= 3:
                text = f"{vals[1]} ({vals[2]})"
            elif len(vals) >= 2:
                text = str(vals[1])
            else:
                return
            self.copy_to_clipboard(text, feedback_label="Judul + Vibe")

        def on_selection(self, _event):
            selection = self.results.selection()
            if not selection:
                self.selected_title.set("")
                self.copy_button.configure(state="disabled")
                self.quick_copy_btn.configure(state="disabled")
                return
            values = self.results.item(selection[0], "values")
            if len(values) > 1:
                title = str(values[1])
                self.selected_title.set(title)
                self.copy_button.configure(state="normal")
                self.quick_copy_btn.configure(state="normal")
                self.status.set(f"Terpilih: {title}")

        def open_folder(self):
            if self.saved_path is None:
                return
            opened, error = open_output_folder(self.saved_path.parent)
            if opened:
                self.status.set("Folder hasil sudah dibuka.")
            else:
                messagebox.showwarning(
                    "Folder belum dapat dibuka",
                    f"Hasil tetap tersimpan di:\n{self.saved_path}\n\n{error}",
                    parent=self.root,
                )

    root = tk.Tk()
    TitleGeneratorApp(root)
    root.mainloop()
    return 0


def main():
    try:
        engine = load_engine()
        if len(sys.argv) > 1:
            sys.argv[0] = "flowork-title-gen"
            engine.main()
            return 0
        return run_gui(engine)
    except Exception as error:
        show_message("--error", "Title Generator gagal", str(error))
        return 1


if __name__ == "__main__":
    sys.exit(main())
