#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""
Flowork OS Sovereign Agent Runner
Direct execution engine for Mr. Flow AI without WebKit browser overhead.
Bypasses legacy web sidebar: executes mrflow CLI, streams real-time telemetry,
synthesizes streaming voice via PersonaPlex, and feeds the living desktop HUD.
"""

import os
import sys
import re
import json
import time
import socket
import signal
import selectors
import threading
import subprocess
import urllib.request
import uuid

HOME = os.environ.get("HOME", os.path.expanduser("~"))
USER = os.environ.get("USER", "mrflow")
LOG_PATH = f"/tmp/flowork-agent-runner-{USER}.log"


def log_runner(msg):
    ts = time.strftime("%Y-%m-%d %H:%M:%S")
    line = f"[{ts}] [AGENT-RUNNER] {msg}\n"
    fd = None
    try:
        flags = os.O_WRONLY | os.O_CREAT | os.O_APPEND
        flags |= getattr(os, "O_CLOEXEC", 0) | getattr(os, "O_NOFOLLOW", 0)
        fd = os.open(LOG_PATH, flags, 0o600)
        os.fchmod(fd, 0o600)
        with os.fdopen(fd, "a", encoding="utf-8") as f:
            fd = None
            f.write(line)
    except OSError:
        print("[AGENT-RUNNER] diagnostic log write failed", file=sys.stderr)
    finally:
        if fd is not None:
            os.close(fd)
    print(line, end="", file=sys.stderr)


def sanitize_clause(text: str) -> str:
    """Strips markdown and formats text cleanly for voice synthesis."""
    if not text:
        return ""
    text = re.sub(r'```[\s\S]*?```', '', text)
    text = re.sub(r'`[^`]*`', '', text)
    text = re.sub(r'https?://\S+', '', text)
    text = re.sub(r'\|[^\n]+\|', '', text)
    text = re.sub(r'</?speech>', '', text, flags=re.IGNORECASE)
    # Strip non-Latin scripts
    text = re.sub(r'[^\x00-\x7F\u00C0-\u024F\s\.,!\?\'\-]', ' ', text)
    # Strip markdown symbols & emojis
    text = re.sub(r'[#*_~>\[\]\(\)\{\}\\\|/+=^%$@&<>]', ' ', text)
    return ' '.join(text.split()).strip()


ABBREV_SET = {'mr.', 'dr.', 'prof.', 'no.', 'vs.', 'dll.', 'dsb.', 'dst.', 'etc.', 'inc.', 'ltd.'}

ACTIVITY_LINE_LIMIT = 5
ACTIVITY_LINE_LENGTH = 96
ACTIVITY_FEED_LIMIT = 32
ACTIVITY_SECRET_RE = re.compile(
    r"""(?i)(["']?\b(?:api[_-]?key|secret|token|password|passwd|authorization)\b["']?\s*[:=]\s*(?:Bearer\s+)?["']?)([^\s,;}'"]+)(["']?)"""
)
ACTIVITY_TOKEN_RE = re.compile(
    r"\b(?:sk-[A-Za-z0-9_-]{16,}|gh[pousr]_[A-Za-z0-9_]{16,}|AKIA[A-Z0-9]{16})\b"
)
ACTIVITY_BEARER_RE = re.compile(r"(?i)\bBearer\s+\S+")


def _tool_name(event):
    if not isinstance(event, dict):
        return ""
    return str(event.get("tool_name") or event.get("tool") or event.get("name") or "")[:96]


def _tool_arguments(event):
    if not isinstance(event, dict):
        return {}
    for key in ("parameters", "args", "arguments", "input"):
        value = event.get(key)
        if isinstance(value, dict):
            return value
    return {}


def _argument_value(arguments, *keys):
    for key in keys:
        value = arguments.get(key)
        if isinstance(value, str) and value.strip():
            return value.strip()
    return ""


def _result_text(value, depth=0):
    if depth > 4 or value is None:
        return ""
    if isinstance(value, str):
        text = value[:8192]
        try:
            decoded = json.loads(text)
        except (json.JSONDecodeError, TypeError):
            return text
        if isinstance(decoded, (dict, list)):
            return _result_text(decoded, depth + 1)
        return text
    if isinstance(value, list):
        return "\n".join(
            text for text in (_result_text(item, depth + 1) for item in value) if text
        )[:8192]
    if isinstance(value, dict):
        path = value.get("file_path") or value.get("path")
        if isinstance(path, str) and path:
            details = [f"Saved: {path}"]
            width = value.get("width")
            height = value.get("height")
            if isinstance(width, (int, float)) and isinstance(height, (int, float)):
                details.append(f"Image: {int(width)}x{int(height)}")
            return "\n".join(details)
        for key in ("text", "content", "output", "stdout", "message", "result"):
            if key in value:
                text = _result_text(value[key], depth + 1)
                if text:
                    return text
    return ""


def _safe_activity_lines(value, limit=ACTIVITY_LINE_LIMIT):
    text = _result_text(value) if not isinstance(value, str) else value[:8192]
    if not text or "base64," in text[:512].lower():
        return []

    lines = []
    for raw_line in text.splitlines():
        if len(raw_line) > 2048 and not any(char.isspace() for char in raw_line):
            continue
        line = "".join(char for char in raw_line if char.isprintable() or char == "\t")
        if "-----BEGIN" in line and "PRIVATE KEY-----" in line:
            line = "[REDACTED PRIVATE KEY]"
        line = ACTIVITY_SECRET_RE.sub(r"\1[REDACTED]\3", line)
        line = ACTIVITY_TOKEN_RE.sub("[REDACTED]", line)
        line = ACTIVITY_BEARER_RE.sub("Bearer [REDACTED]", line)
        line = line.rstrip()
        if not line.strip():
            continue
        if len(line) > ACTIVITY_LINE_LENGTH:
            line = line[:ACTIVITY_LINE_LENGTH - 3] + "..."
        lines.append(line)
        if len(lines) >= limit:
            break
    return lines


def _patch_activity_lines(value, limit=ACTIVITY_LINE_LIMIT):
    if not isinstance(value, str):
        return []
    lines = []
    for raw_line in value[:8192].splitlines():
        if raw_line.startswith(("***", "@@", "--- ", "+++ ")):
            continue
        prefix = raw_line[:1]
        if prefix not in ("-", "+"):
            continue
        content = _safe_activity_lines(raw_line[1:].lstrip(), limit=1)
        if content:
            lines.append(f"{prefix} {content[0]}")
        if len(lines) >= limit:
            break
    return lines


def _tool_activity_payload(tool_event, phase, result_event=None):
    tool_name = _tool_name(tool_event)
    if not tool_name:
        return None

    name = tool_name.lower()
    arguments = _tool_arguments(tool_event)
    if any(token in name for token in ("screenshot", "screen_capture", "capture_screen")):
        action, morphology = "SCREENSHOT", "morph-camera"
    elif "replace" in name or "patch" in name or "diff" in name:
        action, morphology = "REPLACE", "morph-diff"
    elif any(token in name for token in ("edit", "write", "create_file")):
        action, morphology = "EDIT", "morph-blueprint"
    elif any(token in name for token in ("read", "view", "inspect", "open_file")):
        action, morphology = "READ", "morph-laser"
    elif any(token in name for token in ("search", "grep", "find")):
        action, morphology = "SEARCH", "morph-radar"
    else:
        action, morphology = "TOOL", "morph-terminal"

    file_path = _argument_value(
        arguments, "AbsolutePath", "TargetFile", "FilePath", "file_path", "path", "filename"
    )
    safe_file_path = _safe_activity_lines(file_path, limit=1)
    file_path = safe_file_path[0] if safe_file_path else ""
    if not file_path and action == "SCREENSHOT":
        file_path = _argument_value(arguments, "target", "Target")
    file_label = re.split(r"[/\\]", file_path.rstrip("/\\"))[-1] if file_path else ""

    logs = []
    if action == "REPLACE":
        old_text = _argument_value(
            arguments, "OldString", "old_string", "old_text", "search", "target"
        )
        new_text = _argument_value(
            arguments, "NewString", "new_string", "new_text", "replace", "replacement"
        )
        if old_text or new_text:
            logs.extend(f"- {line}" for line in _safe_activity_lines(old_text, limit=2))
            logs.extend(f"+ {line}" for line in _safe_activity_lines(new_text, limit=3))
        else:
            patch = _argument_value(arguments, "patch", "Patch", "diff", "Diff")
            logs = _patch_activity_lines(patch)
    elif action == "EDIT":
        old_content = _argument_value(
            arguments,
            "OldContent",
            "old_content",
            "PreviousContent",
            "previous_content",
            "OldString",
            "old_string",
            "old_text",
        )
        content = _argument_value(
            arguments,
            "content",
            "Content",
            "new_content",
            "NewContent",
            "NewString",
            "new_string",
            "new_text",
        )
        logs.extend(f"- {line}" for line in _safe_activity_lines(old_content, limit=2))
        logs.extend(f"+ {line}" for line in _safe_activity_lines(content))
    elif action == "READ":
        if phase == "running":
            logs = ["READING FILE"]
        else:
            logs = _safe_activity_lines(_result_text(result_event))
    elif action == "SCREENSHOT":
        if phase == "running":
            target = _argument_value(arguments, "target", "Target") or "screen"
            logs = [f"CAPTURING {target.upper()}"]
        else:
            logs = _safe_activity_lines(_result_text(result_event))
    elif result_event:
        logs = _safe_activity_lines(_result_text(result_event))

    if not logs:
        logs = [f"{action} {phase.upper()}"]

    result_error = False
    if isinstance(result_event, dict):
        result_error = bool(
            result_event.get("is_error")
            or result_event.get("error")
            or result_event.get("status") == "error"
        )
    status = "error" if result_error else phase
    exit_code = -1 if status == "running" else (1 if status == "error" else 0)
    command = file_label or tool_name
    activity = {
        "tool_name": tool_name,
        "action": action,
        "morphology": morphology,
        "command": command,
        "file_path": file_path or None,
        "logs": logs[:ACTIVITY_LINE_LIMIT],
        "status": status,
        "timestamp": time.time(),
    }

    return {
        "state": "tool_use",
        "tool_name": tool_name,
        "morphology": morphology,
        "action": action,
        "amplitude": 0.0,
        "command": command,
        "logs": logs[:ACTIVITY_LINE_LIMIT],
        "exit_code": exit_code,
        "status": status,
        "args": {"file_path": file_label} if file_label else {},
        "agent_activity": activity,
    }


def _update_activity_feed(feed, activity, phase):
    updated = list(feed)
    if phase == "running" or not updated:
        updated.insert(0, activity)
    else:
        updated[0] = activity
    return updated[:ACTIVITY_FEED_LIMIT]


def extract_sentences_streaming(buf: str, is_final: bool = False):
    """Splits a streaming text buffer into sentence-length chunks for voice synthesis."""
    sentences = []
    while True:
        pattern = r'([\.\!\?]+(?:\s+|\n+|$)|[\n]{1,})' if is_final else r'([\.\!\?]+(?:\s+|\n+)|[\n]{2,})'
        m = re.search(pattern, buf)
        if not m:
            break
        split_pos = m.end()
        candidate = buf[:split_pos].strip()

        # Avoid splitting list item numbers like '1.' or '2.'
        if re.match(r'^\s*\d+[\.\)]\s*$', candidate):
            if not is_final:
                break

        last_word = candidate.split()[-1].lower() if candidate.split() else ''
        if last_word in ABBREV_SET and not is_final:
            m2 = re.search(pattern, buf[split_pos:])
            if not m2:
                break
            split_pos += m2.end()
            candidate = buf[:split_pos].strip()

        clean_c = sanitize_clause(candidate)
        if len(clean_c) >= 3:
            sentences.append(clean_c)
        buf = buf[split_pos:].lstrip()

    return sentences, buf


class FloworkAgentRunner:
    """
    Sovereign headless runner for mrflow CLI.
    Emits real-time callbacks directly to GTK/Cairo HUD and PersonaPlex voice.
    """
    def __init__(self, event_callback=None):
        self.event_callback = event_callback or (lambda event_type, payload: None)
        self.active_proc = None
        self.current_session_id = None
        self.current_workspace = HOME
        self.is_busy = False
        self.turn_lock = threading.Lock()
        self.active_turn_id = 0
        self.message_queue = []
        self.queue_lock = threading.Lock()
        self.pending_tool_event = None
        self.activity_feed = []

    def set_callback(self, cb):
        self.event_callback = cb

    def publish_tool_activity(self, tool_event, phase, result_event=None):
        payload = _tool_activity_payload(tool_event, phase, result_event)
        if not payload:
            return
        activity = payload.get("agent_activity")
        if isinstance(activity, dict):
            self.activity_feed = _update_activity_feed(self.activity_feed, activity, phase)
            payload["activity_feed"] = self.activity_feed
        try:
            theme_dir = "/opt/floworkos/theme"
            if theme_dir not in sys.path:
                sys.path.insert(0, theme_dir)
            import flowork_neural_bridge
            if flowork_neural_bridge.set_neural_state(**payload) is False:
                log_runner("HUD activity state update was rejected by the neural bridge")
        except Exception as exc:
            log_runner(f"HUD activity update failed ({type(exc).__name__})")

    def begin_tool_activity(self, event):
        self.pending_tool_event = event
        self.publish_tool_activity(event, "running")

    def complete_tool_activity(self, event, phase="done"):
        source = self.pending_tool_event or event
        self.publish_tool_activity(source, phase, event)
        self.pending_tool_event = None

    def handle_tool_result(self, event):
        self.complete_tool_activity(event)
        self.event_callback("tool_result", event)

    def is_running(self):
        return self.is_busy and self.active_proc is not None

    def enqueue(self, prompt: str, session_id: str = None, workspace: str = None, new_session: bool = False, attachment: dict = None):
        msg_id = str(uuid.uuid4())[:8]
        disp = prompt.strip()[:140] if prompt and prompt.strip() else (os.path.basename(attachment.get("path", "")) if attachment and "path" in attachment else "Instruction")
        item = {
            "id": msg_id,
            "prompt": prompt,
            "session_id": session_id,
            "workspace": workspace,
            "new_session": new_session,
            "attachment": attachment,
            "created_at": time.time(),
            "display_text": disp
        }
        with self.queue_lock:
            self.message_queue.append(item)
        log_runner(f"QUEUED MESSAGE #{msg_id} added. Total queued: {len(self.message_queue)}")
        self.event_callback("queue_updated", {"queue": list(self.message_queue), "count": len(self.message_queue)})
        return item

    def get_queue(self):
        with self.queue_lock:
            return list(self.message_queue)

    def remove_from_queue(self, msg_id: str):
        removed = None
        with self.queue_lock:
            for i, it in enumerate(self.message_queue):
                if it["id"] == msg_id:
                    removed = self.message_queue.pop(i)
                    break
        if removed:
            self.event_callback("queue_updated", {"queue": list(self.message_queue), "count": len(self.message_queue)})
        return removed

    def promote_queued_message(self, msg_id: str):
        item = self.remove_from_queue(msg_id)
        if item:
            log_runner(f"PROMOTING QUEUED MESSAGE #{msg_id}: aborting active turn and dispatching immediately")
            self.abort()
            time.sleep(0.06)
            self.run_prompt_async(
                prompt=item["prompt"],
                session_id=item.get("session_id") or self.current_session_id,
                workspace=item.get("workspace") or self.current_workspace,
                new_session=item.get("new_session", False),
                attachment=item.get("attachment")
            )
        return item

    def clear_queue(self):
        with self.queue_lock:
            self.message_queue.clear()
        self.event_callback("queue_updated", {"queue": [], "count": 0})

    def abort(self):
        """Immediately aborts running agent turn cleanly with zero zombies."""
        with self.turn_lock:
            if not self.active_proc:
                self.is_busy = False
                return
            proc = self.active_proc
            self.active_proc = None
            self.is_busy = False

        log_runner(f"Aborting agent process PID {proc.pid}")
        try:
            # Send stop to voice daemon
            subprocess.Popen(["flowork-say", "--stop"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        except Exception:
            pass

        try:
            pgid = os.getpgid(proc.pid)
            os.killpg(pgid, signal.SIGTERM)
            time.sleep(0.08)
            if proc.poll() is None:
                os.killpg(pgid, signal.SIGKILL)
        except Exception as e:
            try:
                proc.kill()
            except Exception:
                pass
        log_runner("Agent process terminated cleanly")

    def run_prompt_async(self, prompt: str, session_id: str = None, workspace: str = None, new_session: bool = False, attachment: dict = None):
        """Starts agent turn in a background worker thread or queues it if busy."""
        with self.turn_lock:
            if self.is_busy:
                log_runner(f"Runner is BUSY with turn #{self.active_turn_id}: enqueuing prompt.")
                return self.enqueue(prompt, session_id, workspace, new_session, attachment)

        t = threading.Thread(
            target=self._execute_turn,
            args=(prompt, session_id, workspace, new_session, attachment),
            daemon=True
        )
        t.start()
        return t

    def _execute_turn(self, prompt: str, session_id: str = None, workspace: str = None, new_session: bool = False, attachment: dict = None):
        if not prompt or not prompt.strip():
            if not attachment:
                return
            prompt = "Inspect the attached file."

        with self.turn_lock:
            self.active_turn_id += 1
            my_turn_id = self.active_turn_id
            self.is_busy = True

        if new_session:
            self.current_session_id = None
        elif session_id:
            self.current_session_id = session_id

        ws = workspace or self.current_workspace or HOME
        if not os.path.isdir(ws):
            ws = HOME
        self.current_workspace = ws

        # Process attachment directive
        if attachment and isinstance(attachment, dict):
            att_path = attachment.get("path")
            kb = attachment.get("size_kb", 0)
            if attachment.get("type") == "image":
                prompt = (
                    f'[User Attached Screenshot: {att_path} ({kb} KB)]\n'
                    f'SYSTEM DIRECTIVE: The user has attached a screenshot at "{att_path}". '
                    f'You MUST execute view_file with AbsolutePath="{att_path}" to visually inspect the image before answering.\n\n'
                    f'User Instruction/Question:\n{prompt}'
                )
            else:
                prompt = (
                    f'[User Attached File: {att_path} ({kb} KB)]\n'
                    f'SYSTEM DIRECTIVE: The user has attached file "{att_path}". Inspect it if relevant.\n\n'
                    f'User Instruction/Question:\n{prompt}'
                )

        log_runner(
            f"STARTING SOVEREIGN TURN #{my_turn_id}: prompt_chars={len(prompt)}, "
            f"has_session={bool(self.current_session_id)}, has_workspace={bool(ws)}"
        )

        # 0. Time-Machine Pre-Turn Snapshot (Instant atomic state anchor)
        try:
            tm_bin = "/opt/floworkos/bin/flowork-timemachine"
            if os.path.exists(tm_bin) and ws and os.path.isdir(ws):
                subprocess.Popen(
                    [tm_bin, "snapshot", "-w", ws, "-s", str(self.current_session_id or "default"), "-t", str(my_turn_id), "-p", f"MrFlow turn #{my_turn_id}"],
                    stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL
                )
        except Exception as e:
            log_runner(f"Time-machine snapshot non-fatal notice ({type(e).__name__})")

        # 1. Check Voice Mode Status
        voice_flag = f"/run/user/{os.getuid()}/flowork-voice-mode.enabled"
        voice_mode_on = os.path.exists(voice_flag)
        if voice_mode_on:
            voice_prompt_directive = (
                "\n\n[VOICE MODE ACTIVE — SOVEREIGN DUAL-MODALITY & ZERO-TEXT-REDUNDANCY MANDATE:\n"
                "The user is listening to your answer aloud through speakers.\n"
                "1. TURN-START INTENT: At the start of the turn if you plan to use tools, state your initial intention inside <speech>...</speech> in spoken Indonesian (e.g. <speech>Sebentar saya periksa dulu...</speech>). Intermediate tool calls will execute silently in background to avoid audio clutter.\n"
                "2. FULL FINAL ANSWER: When all tools finish and you conclude the turn (or when no tools are needed), deliver your full, comprehensive conversational response inside <speech>...</speech>. Explain your findings, insights, and recommendations thoroughly in fluent Indonesian.\n"
                "3. ZERO REDUNDANCY IN TEXT: Voice is the primary medium. DO NOT rewrite, summarize, or mirror spoken explanations in markdown text outside <speech>. NEVER generate unprompted tables, lists, or visual cards. Text area is reserved STRICTLY for raw code snippets, diffs, or terminal commands explicitly requested by the user. If the user did not ask for code or command execution, leave the text area 100% EMPTY.]"
            )
            prompt_to_run = prompt + voice_prompt_directive
        else:
            prompt_to_run = prompt

        # 2. Build mrflow CLI Command
        cmd = ["/usr/local/bin/mrflow", "-p", prompt_to_run, "-o", "stream-json"]
        if self.current_session_id:
            cmd.extend(["--resume", self.current_session_id])

        # Whitelist extra directories
        screenshots_dir = os.path.join(HOME, "Pictures", "Screenshots")
        os.makedirs(screenshots_dir, exist_ok=True)
        artifacts_dir = "/opt/floworkos/documents/artifacts"
        os.makedirs(artifacts_dir, exist_ok=True)
        for extra_dir in [screenshots_dir, "/opt/floworkos/screenshots", artifacts_dir, "/tmp"]:
            if os.path.isdir(extra_dir):
                cmd.extend(["--include-directories", extra_dir])

        # 3. Prepare Environment
        env = dict(os.environ)
        env["TERM"] = "xterm-256color"
        env["HOME"] = HOME
        mrflow_env_path = "/opt/floworkos/system/mrflow.env"
        if os.path.exists(mrflow_env_path):
            try:
                with open(mrflow_env_path, "r", encoding="utf-8") as f:
                    for line in f:
                        line = line.strip()
                        if line.startswith("export "):
                            k, _, v = line[7:].partition("=")
                            env[k.strip()] = v.strip(' "\'')
            except Exception as e:
                log_runner(f"Failed to load mrflow.env ({type(e).__name__})")
        env.setdefault("FLOWORK_CONNECTOR_URL", "http://127.0.0.1:9099")
        env.setdefault("GOOGLE_GEMINI_BASE_URL", "http://127.0.0.1:9099")
        env.setdefault("FLOWORK_API_KEY", "flowork-sovereign-token")
        env.setdefault("GEMINI_API_KEY", "flowork-sovereign-token")

        # 4. Spawn Subprocess
        proc = None
        try:
            proc = subprocess.Popen(
                cmd,
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
                bufsize=1,
                cwd=ws,
                env=env,
                start_new_session=True
            )
            with self.turn_lock:
                self.active_proc = proc

            self.event_callback("turn_start", {"turn_id": my_turn_id, "prompt": prompt})
            self.pending_tool_event = None

            last_activity = [time.time()]
            INFERENCE_TIMEOUT = 360.0

            def _drain_stderr(pipe):
                try:
                    for err_l in iter(pipe.readline, ''):
                        err_str = err_l.strip()
                        if err_str:
                            last_activity[0] = time.time()
                            log_runner(f"STDERR received: chars={len(err_str)}")
                            self.event_callback("stderr", {"text": err_str})
                except Exception:
                    pass
                finally:
                    try:
                        pipe.close()
                    except Exception:
                        pass

            err_thread = threading.Thread(target=_drain_stderr, args=(proc.stderr,), daemon=True)
            err_thread.start()

            sel = selectors.DefaultSelector()
            sel.register(proc.stdout, selectors.EVENT_READ)

            # Voice synthesis streaming buffer state
            in_speech_tag = False
            speech_tag_detected = False
            speech_tag_used_in_turn = False
            speech_stream_buffer = ""
            first_voice_chunk_dispatched = False
            auto_voice_direct_mode = False
            content_since_last_speech = 0
            tool_voice_count = [0]

            def dispatch_voice_stream(text_to_speak: str, reset: bool = False):
                def _voice_worker():
                    try:
                        payload = json.dumps({"text": text_to_speak, "reset": reset}).encode("utf-8")
                        req = urllib.request.Request(
                            "http://127.0.0.1:8998/stream/push",
                            data=payload,
                            headers={"Content-Type": "application/json"}
                        )
                        with urllib.request.urlopen(req, timeout=4) as resp:
                            pass
                    except Exception as ex:
                        log_runner(f"Voice stream push error ({type(ex).__name__})")
                threading.Thread(target=_voice_worker, daemon=True).start()

            def vocalize_tool_use(event):
                nonlocal first_voice_chunk_dispatched
                nonlocal in_speech_tag, speech_tag_detected, auto_voice_direct_mode, content_since_last_speech, speech_stream_buffer
                if not voice_mode_on:
                    return

                try:
                    tool_voice_count[0] += 1

                    # Flush pending pre-tool model intent
                    pending_model_text = speech_stream_buffer.strip()
                    in_speech_tag = False
                    speech_tag_detected = False
                    auto_voice_direct_mode = False
                    content_since_last_speech = 0
                    speech_stream_buffer = ""

                    if pending_model_text:
                        sents, rem = extract_sentences_streaming(pending_model_text, is_final=True)
                        for s in sents:
                            if len(s) >= 3:
                                r_reset = not first_voice_chunk_dispatched
                                first_voice_chunk_dispatched = True
                                log_runner(f"VOICE PRE-TOOL INTENT: chars={len(s)}")
                                dispatch_voice_stream(s, reset=r_reset)
                        if rem.strip():
                            clean_rem = sanitize_clause(rem)
                            if len(clean_rem) >= 3:
                                r_reset = not first_voice_chunk_dispatched
                                first_voice_chunk_dispatched = True
                                log_runner(f"VOICE PRE-TOOL INTENT (REM): chars={len(clean_rem)}")
                                dispatch_voice_stream(clean_rem, reset=r_reset)

                    # Only vocalize Tool #1 at the START of turn. Intermediate tools execute silently.
                    if tool_voice_count[0] > 1 or first_voice_chunk_dispatched:
                        log_runner(f"TOOL #{tool_voice_count[0]} vocalization muted (silent background run)")
                        return

                    tool_name = (event.get("tool_name") or event.get("tool") or "").lower()
                    params = event.get("parameters") or event.get("args") or {}

                    voice_intent = params.get("voice_intent") or params.get("reason_voice") or params.get("reason")
                    if voice_intent and isinstance(voice_intent, str) and len(voice_intent.strip()) > 3:
                        spoken = voice_intent.strip()
                    else:
                        action = params.get("toolAction") or params.get("toolSummary") or ""
                        action_lower = action.lower() if isinstance(action, str) else ""

                        if tool_name in ("search_web", "read_url_content") or "web" in action_lower or "brows" in action_lower:
                            spoken = "Gua cari referensi di web dulu ya bro..."
                        elif "test" in action_lower:
                            spoken = "Gua lagi jalankan pengujian sistem dulu ya bro..."
                        elif "git" in action_lower or "commit" in action_lower:
                            spoken = "Gua cek status dan sinkronisasi git dulu bro..."
                        elif "search" in action_lower or "analyz" in action_lower:
                            spoken = "Gua telusuri berkas kodenya dulu..."
                        elif "view" in action_lower or "read" in action_lower:
                            fname = os.path.basename(params.get("AbsolutePath") or params.get("TargetFile") or params.get("file_path") or "")
                            spoken = f"Gua periksa berkas {fname} dulu bro..." if fname else "Gua baca berkas kodenya dulu..."
                        elif "write" in action_lower or "edit" in action_lower or "replac" in action_lower:
                            fname = os.path.basename(params.get("TargetFile") or params.get("target") or "")
                            spoken = f"Gua simpan perubahan ke berkas {fname}..." if fname else "Gua perbarui kodenya dulu..."
                        elif "upload" in action_lower or "push" in action_lower:
                            spoken = "Gua upload pembaruan ke repositori sistem ya bro..."
                        elif tool_name in ("run_command", "bash"):
                            cmd_str = (params.get("CommandLine") or params.get("command") or "").lower()
                            if "git" in cmd_str:
                                spoken = "Gua jalankan sinkronisasi git dulu..."
                            elif "systemctl" in cmd_str:
                                spoken = "Gua kelola layanan sistem dulu bro..."
                            elif "python" in cmd_str or "cargo" in cmd_str:
                                spoken = "Gua jalankan proses eksekusi kode dulu..."
                            else:
                                spoken = "Gua jalankan perintah terminal-nya dulu bro..."
                        else:
                            spoken = f"Gua jalankan {tool_name} dulu bro..."

                    clean = sanitize_clause(spoken)
                    if len(clean) >= 3:
                        first_voice_chunk_dispatched = True
                        log_runner(f"VOICE PRE-TOOL INTENT #{tool_voice_count[0]}: chars={len(clean)}")
                        dispatch_voice_stream(clean, reset=True)
                except Exception as e:
                    log_runner(f"Error in vocalize_tool_use ({type(e).__name__})")

            def process_voice_delta(delta: str):
                nonlocal in_speech_tag, speech_tag_detected, speech_tag_used_in_turn
                nonlocal speech_stream_buffer, first_voice_chunk_dispatched
                nonlocal auto_voice_direct_mode, content_since_last_speech

                if not voice_mode_on:
                    return

                speech_stream_buffer += delta
                content_since_last_speech += len(delta)

                if not in_speech_tag:
                    lower_buf = speech_stream_buffer.lower()
                    if "<speech>" in lower_buf:
                        in_speech_tag = True
                        speech_tag_detected = True
                        speech_tag_used_in_turn = True
                        auto_voice_direct_mode = False
                        idx = lower_buf.find("<speech>") + len("<speech>")
                        speech_stream_buffer = speech_stream_buffer[idx:]
                        content_since_last_speech = 0
                    elif not speech_tag_used_in_turn and content_since_last_speech >= 30:
                        trimmed = speech_stream_buffer.lstrip()
                        if not (trimmed.startswith("#") or trimmed.startswith("|") or trimmed.startswith("```") or trimmed.startswith("---")):
                            auto_voice_direct_mode = True
                            in_speech_tag = True
                    elif speech_tag_used_in_turn:
                        last_angle = speech_stream_buffer.rfind('<')
                        if last_angle != -1:
                            speech_stream_buffer = speech_stream_buffer[last_angle:]
                        else:
                            speech_stream_buffer = ""

                if in_speech_tag:
                    lower_buf = speech_stream_buffer.lower()
                    if not auto_voice_direct_mode and "</speech>" in lower_buf:
                        idx = lower_buf.find("</speech>")
                        inside_speech = speech_stream_buffer[:idx]

                        tail = speech_stream_buffer[idx + len("</speech>"):]
                        last_angle = tail.rfind('<')
                        speech_stream_buffer = tail[last_angle:] if last_angle != -1 else ""

                        in_speech_tag = False
                        auto_voice_direct_mode = False
                        content_since_last_speech = 0

                        sents, rem = extract_sentences_streaming(inside_speech, is_final=True)
                        for s in sents:
                            if len(s) >= 3:
                                r_reset = not first_voice_chunk_dispatched
                                first_voice_chunk_dispatched = True
                                log_runner(f"VOICE CLAUSE (FINAL): chars={len(s)}")
                                dispatch_voice_stream(s, reset=r_reset)
                        if rem.strip():
                            clean = sanitize_clause(rem)
                            if len(clean) >= 3:
                                r_reset = not first_voice_chunk_dispatched
                                first_voice_chunk_dispatched = True
                                log_runner(f"VOICE CLAUSE (FINAL REM): chars={len(clean)}")
                                dispatch_voice_stream(clean, reset=r_reset)
                    else:
                        sents, speech_stream_buffer = extract_sentences_streaming(speech_stream_buffer, is_final=False)
                        for s in sents:
                            if len(s) >= 3:
                                r_reset = not first_voice_chunk_dispatched
                                first_voice_chunk_dispatched = True
                                log_runner(f"VOICE CLAUSE (STREAM): chars={len(s)}")
                                dispatch_voice_stream(s, reset=r_reset)

            # 5. Main Stream Reading Loop
            full_text_accum = ""
            while True:
                if proc.poll() is not None:
                    # Drain remaining lines
                    for line in iter(proc.stdout.readline, ''):
                        trimmed = line.strip()
                        if trimmed and trimmed.startswith("{") and trimmed.endswith("}"):
                            try:
                                ev = json.loads(trimmed)
                                ev_type = ev.get("type")
                                if ev_type == "init":
                                    self.current_session_id = ev.get("session_id")
                                    self.event_callback("init", {"session_id": self.current_session_id})
                                elif ev_type in ("content", "message"):
                                    c_txt = ev.get("content") or ev.get("text") or ""
                                    if c_txt:
                                        full_text_accum += c_txt
                                        process_voice_delta(c_txt)
                                        self.event_callback("content", {"text": c_txt, "full": full_text_accum})
                                elif ev_type == "tool_use":
                                    self.begin_tool_activity(ev)
                                    vocalize_tool_use(ev)
                                    self.event_callback("tool_use", ev)
                                elif ev_type == "tool_result":
                                    self.handle_tool_result(ev)
                                elif ev_type in ("result", "done"):
                                    c_txt = ev.get("result") or ev.get("summary") or ev.get("text") or ""
                                    if c_txt:
                                        full_text_accum += c_txt
                                    self.event_callback("done", {"summary": c_txt, "full": full_text_accum})
                            except Exception:
                                pass
                    break

                events = sel.select(timeout=0.3)
                if events:
                    line = proc.stdout.readline()
                    if not line:
                        break
                    last_activity[0] = time.time()
                    trimmed = line.strip()
                    if trimmed and trimmed.startswith("{") and trimmed.endswith("}"):
                        try:
                            ev = json.loads(trimmed)
                            ev_type = ev.get("type")
                            if ev_type == "init":
                                self.current_session_id = ev.get("session_id")
                                log_runner("SESSION INITIALIZED")
                                self.event_callback("init", {"session_id": self.current_session_id})
                            elif ev_type in ("content", "message"):
                                c_txt = ev.get("content") or ev.get("text") or ""
                                if c_txt:
                                    full_text_accum += c_txt
                                    process_voice_delta(c_txt)
                                    self.event_callback("content", {"text": c_txt, "full": full_text_accum})
                            elif ev_type == "thought":
                                th_txt = ev.get("thought") or ev.get("text") or ""
                                if th_txt:
                                    self.event_callback("thought", {"text": th_txt})
                            elif ev_type == "tool_use":
                                self.begin_tool_activity(ev)
                                vocalize_tool_use(ev)
                                self.event_callback("tool_use", ev)
                            elif ev_type == "tool_result":
                                self.handle_tool_result(ev)
                            elif ev_type in ("result", "done"):
                                c_txt = ev.get("result") or ev.get("summary") or ev.get("text") or ""
                                if c_txt:
                                    full_text_accum += c_txt
                                self.event_callback("done", {"summary": c_txt, "full": full_text_accum})
                                break
                            elif ev_type == "error":
                                err_msg = ev.get("message") or ev.get("error") or "Unknown engine error"
                                self.event_callback("error", {"message": err_msg})
                                break
                        except Exception as e:
                            log_runner(f"Failed to parse NDJSON line: chars={len(trimmed)}, error={type(e).__name__}")

                # Watchdog check
                if time.time() - last_activity[0] > INFERENCE_TIMEOUT:
                    log_runner(f"INFERENCE TIMEOUT EXCEEDED ({INFERENCE_TIMEOUT}s): aborting stalled turn")
                    self.abort()
                    self.event_callback("error", {"message": f"Turn timed out after {INFERENCE_TIMEOUT}s"})
                    break

            proc.wait(timeout=2.0)
            exit_code = proc.returncode or 0
            log_runner(f"Turn #{my_turn_id} completed with exit code {exit_code}")

            # Flush any remaining voice stream
            if voice_mode_on and speech_stream_buffer.strip():
                clean_tail = sanitize_clause(speech_stream_buffer)
                if len(clean_tail) >= 3:
                    dispatch_voice_stream(clean_tail, reset=not first_voice_chunk_dispatched)

            self.event_callback("turn_finish", {
                "turn_id": my_turn_id,
                "exit_code": exit_code,
                "full_text": full_text_accum
            })

        except Exception as ex:
            log_runner(f"Exception during turn #{my_turn_id} ({type(ex).__name__})")
            self.event_callback("error", {"message": str(ex)})
        finally:
            if self.pending_tool_event:
                self.publish_tool_activity(
                    self.pending_tool_event,
                    "error",
                    {"is_error": True},
                )
                self.pending_tool_event = None
            with self.turn_lock:
                if self.active_proc == proc:
                    self.active_proc = None
                self.is_busy = False

            # Reactive auto-dequeue: automatically resume execution with next queued message
            next_turn = None
            with self.queue_lock:
                if self.message_queue:
                    next_turn = self.message_queue.pop(0)

            if next_turn:
                self.event_callback("queue_updated", {"queue": list(self.message_queue), "count": len(self.message_queue)})
                log_runner(
                    f"REACTIVE AUTO-DEQUEUE: Launching queued prompt #{next_turn['id']}: "
                    f"chars={len(next_turn['prompt'])}"
                )
                self.run_prompt_async(
                    prompt=next_turn["prompt"],
                    session_id=next_turn.get("session_id") or self.current_session_id,
                    workspace=next_turn.get("workspace") or self.current_workspace,
                    new_session=next_turn.get("new_session", False),
                    attachment=next_turn.get("attachment")
                )
            else:
                self.event_callback("idle", {})
