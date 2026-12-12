#!/usr/bin/env python3
"""
👑 FLOWORK OS — RECFLOW SOVEREIGN GPU SCREEN RECORDER BACKEND
High-performance NVENC/VAAPI/CPU hardware-accelerated recorder backend.
"""
import sys
import os
import time
import json
import signal
import subprocess
import re
from pathlib import Path

STATE_FILE = "/dev/shm/recflow_state.json"
DEFAULT_VIDEOS_DIR = os.path.expanduser("~/Videos/RecFlow")


def get_default_sink_monitor():
    try:
        sink = subprocess.check_output(["pactl", "get-default-sink"], stderr=subprocess.DEVNULL).decode().strip()
        if sink:
            return f"{sink}.monitor"
    except Exception:
        pass
    return "default"


def get_default_source():
    try:
        src = subprocess.check_output(["pactl", "get-default-source"], stderr=subprocess.DEVNULL).decode().strip()
        if src:
            return src
    except Exception:
        pass
    return "default"


def get_screen_resolution():
    try:
        out = subprocess.check_output("xdpyinfo | grep -E 'dimensions:'", shell=True, stderr=subprocess.DEVNULL).decode()
        m = re.search(r"(\d+x\d+)", out)
        if m:
            return m.group(1)
    except Exception:
        pass
    return "1920x1080"


def has_nvenc():
    try:
        out = subprocess.check_output("ffmpeg -encoders 2>/dev/null | grep h264_nvenc", shell=True).decode()
        return "h264_nvenc" in out
    except Exception:
        return False


def load_state():
    if os.path.exists(STATE_FILE):
        try:
            with open(STATE_FILE, "r") as f:
                return json.load(f)
        except Exception:
            pass
    return {"is_recording": False, "pid": None, "start_time": 0, "file_path": ""}


def save_state(state):
    try:
        with open(STATE_FILE, "w") as f:
            json.dump(state, f, indent=2)
    except Exception:
        pass


def is_pid_alive(pid):
    if not pid:
        return False
    try:
        os.kill(pid, 0)
        return True
    except OSError:
        return False


def get_status():
    state = load_state()
    pid = state.get("pid")
    is_rec = False
    duration = 0
    cur_size = 0

    if pid and is_pid_alive(pid):
        is_rec = True
        duration = int(time.time() - state.get("start_time", time.time()))
        cur_file = state.get("file_path", "")
        if cur_file and os.path.exists(cur_file):
            try:
                cur_size = os.path.getsize(cur_file)
            except Exception:
                cur_size = 0
    else:
        if state.get("is_recording"):
            state["is_recording"] = False
            state["pid"] = None
            save_state(state)

    res = get_screen_resolution()
    nvenc = has_nvenc()

    return {
        "is_recording": is_rec,
        "pid": pid if is_rec else None,
        "duration": duration,
        "current_file": state.get("file_path", "") if is_rec else "",
        "current_size": cur_size,
        "resolution": res,
        "has_nvenc": nvenc,
        "output_dir": DEFAULT_VIDEOS_DIR
    }


def start_recording(params):
    state = load_state()
    if state.get("pid") and is_pid_alive(state.get("pid")):
        return {"status": "error", "message": "Perekaman sedang berlangsung."}

    os.makedirs(DEFAULT_VIDEOS_DIR, exist_ok=True)

    fps = int(params.get("fps", 60))
    quality = params.get("quality", "high")
    audio_mode = params.get("audio_mode", "both")
    resolution = params.get("resolution") or get_screen_resolution()
    display = os.environ.get("DISPLAY", ":0.0")
    if not display.startswith(":"):
        display = ":0.0"

    timestamp = time.strftime("%Y%m%d_%H%M%S")
    out_filename = f"RecFlow_{timestamp}.mp4"
    out_path = os.path.join(DEFAULT_VIDEOS_DIR, out_filename)

    use_nvenc = has_nvenc()

    cmd = ["ffmpeg", "-y"]

    # Video input
    cmd.extend([
        "-f", "x11grab",
        "-draw_mouse", "1",
        "-video_size", resolution,
        "-framerate", str(fps),
        "-i", display
    ])

    # Audio inputs
    audio_inputs = 0
    system_monitor = get_default_sink_monitor()
    mic_source = get_default_source()

    if audio_mode == "system":
        cmd.extend(["-f", "pulse", "-i", system_monitor])
        audio_inputs = 1
    elif audio_mode == "mic":
        cmd.extend(["-f", "pulse", "-i", mic_source])
        audio_inputs = 1
    elif audio_mode == "both":
        cmd.extend(["-f", "pulse", "-i", system_monitor])
        cmd.extend(["-f", "pulse", "-i", mic_source])
        audio_inputs = 2

    # Video encoding
    if use_nvenc:
        preset = "p4"
        cq = "20"
        if quality == "ultra":
            preset = "p6"
            cq = "17"
        elif quality == "efficient":
            preset = "p2"
            cq = "25"

        cmd.extend([
            "-c:v", "h264_nvenc",
            "-preset", preset,
            "-cq", cq,
            "-pix_fmt", "yuv420p"
        ])
    else:
        preset = "veryfast"
        crf = "22"
        if quality == "ultra":
            crf = "18"
        elif quality == "efficient":
            crf = "26"

        cmd.extend([
            "-c:v", "libx264",
            "-preset", preset,
            "-crf", crf,
            "-pix_fmt", "yuv420p"
        ])

    # Audio filter & encoding
    if audio_inputs == 2:
        cmd.extend([
            "-filter_complex", "[1:a][2:a]amix=inputs=2:duration=longest[aout]",
            "-map", "0:v",
            "-map", "[aout]",
            "-c:a", "aac",
            "-b:a", "192k"
        ])
    elif audio_inputs == 1:
        cmd.extend([
            "-c:a", "aac",
            "-b:a", "192k"
        ])
    else:
        cmd.extend(["-an"])

    # Fast start for streaming/quick playback
    cmd.extend(["-movflags", "+faststart", out_path])

    log_path = "/dev/shm/recflow_ffmpeg.log"
    log_file = open(log_path, "w")

    proc = subprocess.Popen(
        cmd,
        stdout=log_file,
        stderr=subprocess.STDOUT,
        stdin=subprocess.DEVNULL,
        start_new_session=True
    )

    # Give ffmpeg 300ms to verify it initialized without instant crash
    time.sleep(0.3)
    if proc.poll() is not None:
        log_file.close()
        err_msg = "Gagal memulai ffmpeg"
        try:
            with open(log_path, "r") as f:
                err_msg = f.read()[-300:]
        except Exception:
            pass
        return {"status": "error", "message": err_msg}

    new_state = {
        "is_recording": True,
        "pid": proc.pid,
        "start_time": time.time(),
        "file_path": out_path,
        "fps": fps,
        "quality": quality,
        "audio_mode": audio_mode
    }
    save_state(new_state)

    return {
        "status": "ok",
        "message": "Perekaman layar dimulai",
        "file_path": out_path,
        "pid": proc.pid
    }


def stop_recording():
    state = load_state()
    pid = state.get("pid")
    file_path = state.get("file_path", "")

    if not pid or not is_pid_alive(pid):
        state["is_recording"] = False
        state["pid"] = None
        save_state(state)
        return {"status": "ok", "message": "Tidak ada proses perekaman aktif."}

    try:
        # SIGINT allows ffmpeg to write moov atom cleanly
        os.kill(pid, signal.SIGINT)
        for _ in range(50):
            if not is_pid_alive(pid):
                break
            time.sleep(0.1)
        if is_pid_alive(pid):
            os.kill(pid, signal.SIGTERM)
            time.sleep(0.5)
            if is_pid_alive(pid):
                os.kill(pid, signal.SIGKILL)
    except Exception as e:
        pass

    state["is_recording"] = False
    state["pid"] = None
    save_state(state)

    file_size = 0
    if os.path.exists(file_path):
        try:
            file_size = os.path.getsize(file_path)
        except Exception:
            pass

    return {
        "status": "ok",
        "message": "Perekaman berhasil disimpan",
        "file_path": file_path,
        "file_size": file_size
    }


def list_recordings():
    os.makedirs(DEFAULT_VIDEOS_DIR, exist_ok=True)
    files = []
    try:
        for entry in os.scandir(DEFAULT_VIDEOS_DIR):
            if entry.is_file() and entry.name.endswith((".mp4", ".mkv", ".webm")):
                stat = entry.stat()
                size_mb = round(stat.st_size / (1024 * 1024), 2)
                date_str = time.strftime("%Y-%m-%d %H:%M:%S", time.localtime(stat.st_mtime))
                files.append({
                    "name": entry.name,
                    "path": entry.path,
                    "size_mb": size_mb,
                    "size_bytes": stat.st_size,
                    "mtime": stat.st_mtime,
                    "date": date_str
                })
        files.sort(key=lambda x: x["mtime"], reverse=True)
    except Exception as e:
        return {"status": "error", "message": str(e), "files": []}

    return {"status": "ok", "files": files}


def open_folder():
    os.makedirs(DEFAULT_VIDEOS_DIR, exist_ok=True)
    for cmd in [["/usr/bin/nemo", DEFAULT_VIDEOS_DIR], ["nemo", DEFAULT_VIDEOS_DIR], ["xdg-open", DEFAULT_VIDEOS_DIR]]:
        try:
            subprocess.Popen(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
            return {"status": "ok", "message": "Folder dibuka"}
        except Exception:
            continue
    return {"status": "error", "message": "Gagal membuka pengelola berkas"}


def play_video(params):
    path = params.get("path")
    if not path or not os.path.exists(path):
        return {"status": "error", "message": "Berkas video tidak ditemukan"}
    try:
        # Prefer mpv or celluloid, then xdg-open
        player = "xdg-open"
        for p in ["mpv", "celluloid", "vlc"]:
            if subprocess.call(["which", p], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL) == 0:
                player = p
                break
        subprocess.Popen([player, path], start_new_session=True)
        return {"status": "ok", "message": f"Memutar video dengan {player}"}
    except Exception as e:
        return {"status": "error", "message": str(e)}


def delete_video(params):
    path = params.get("path")
    if not path or not os.path.exists(path):
        return {"status": "error", "message": "Berkas tidak ditemukan"}
    try:
        # Safety check: ensure file is in DEFAULT_VIDEOS_DIR
        resolved_path = Path(path).resolve()
        resolved_dir = Path(DEFAULT_VIDEOS_DIR).resolve()
        if not str(resolved_path).startswith(str(resolved_dir)):
            return {"status": "error", "message": "Operasi dilarang di luar direktori RecFlow"}

        os.remove(path)
        return {"status": "ok", "message": "Berkas berhasil dihapus"}
    except Exception as e:
        return {"status": "error", "message": str(e)}


def execute(payload):
    action = payload.get("action", "")
    params = payload.get("params", {})

    if action in ("status", "get_status"):
        return get_status()
    elif action in ("start", "start_recording"):
        return start_recording(params)
    elif action in ("stop", "stop_recording"):
        return stop_recording()
    elif action in ("list", "list_recordings"):
        return list_recordings()
    elif action in ("open_folder", "open_directory"):
        return open_folder()
    elif action in ("play", "play_video"):
        return play_video(params)
    elif action in ("delete", "delete_video"):
        return delete_video(params)
    else:
        return {"status": "error", "message": f"Aksi tidak dikenali: {action}"}


if __name__ == "__main__":
    if len(sys.argv) > 1:
        try:
            data = json.loads(sys.argv[1])
            res = execute(data)
            print(json.dumps(res))
        except Exception as e:
            print(json.dumps({"status": "error", "message": str(e)}))
    else:
        # Test status
        print(json.dumps(get_status(), indent=2))
