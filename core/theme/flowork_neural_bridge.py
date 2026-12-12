#!/usr/bin/env python3
# =============================================================================
# 🚀 Flowork Sovereign OS — Neural State Bridge (RAM Shared Memory)
# Real-Time Bridge connecting Mr. Flow Agents, Voice Daemon & Living Wallpaper
# Zero Disk I/O: Atomic JSON updates in /dev/shm
# Co-authored-by: Flowork OS Architecture Board & Dr. Flow <agent@floworkos.com>
# =============================================================================

import os
import json
import sys
import time

STATE_FILE = "/dev/shm/flowork-neural-state.json"
ACTIVITY_FEED_LIMIT = 32

def get_tool_morphology(tool_name: str) -> str:
    """Map tool name to its unique Flowork Sovereign visual morphology."""
    name = (tool_name or "").lower()
    if any(k in name for k in ("screenshot", "screen", "capture", "maim", "camera")):
        return "morph-camera"
    if "replace" in name or "patch" in name or "diff" in name:
        return "morph-diff"
    if "write" in name:
        return "morph-blueprint"
    if any(k in name for k in ("view", "read_file", "cat", "inspect")):
        return "morph-laser"
    if any(k in name for k in ("search_web", "search", "grep", "find")):
        return "morph-radar"
    if any(k in name for k in ("read_url", "url", "web_fetch", "fetch")):
        return "morph-conduit"
    if any(k in name for k in ("invoke_subagent", "manage_subagents", "swarm", "subagent")):
        return "morph-swarm"
    if "manage_task" in name or "task" in name:
        return "morph-pipeline"
    if any(k in name for k in ("schedule", "cron", "timer")):
        return "morph-chronometer"
    if any(k in name for k in ("send_message", "message", "ipc")):
        return "morph-signal"
    if any(k in name for k in ("ask_question", "question", "ask")):
        return "morph-query"
    if any(k in name for k in ("generate_image", "image", "draw")):
        return "morph-canvas"
    if any(k in name for k in ("define_subagent", "foundry")):
        return "morph-foundry"
    return "morph-terminal"

def set_neural_state(state: str, tool_name: str = "", morphology: str = "", action: str = "", amplitude: float = 0.0,
                     command: str = "", logs: list = None, exit_code: int = 0, duration_ms: int = 0, status: str = "",
                     args: dict = None, reason: str = None, agent_activity: dict = None,
                     activity_feed: list = None):
    """
    Atomically updates the neural reactor state in shared memory (/dev/shm).
    state: "idle" | "thinking" | "tool_use" | "speaking"
    """
    try:
        previous = {}
        if os.path.exists(STATE_FILE):
            try:
                with open(STATE_FILE, "r", encoding="utf-8") as rf:
                    value = json.load(rf)
                if isinstance(value, dict):
                    previous = value
            except (OSError, ValueError) as exc:
                print(
                    f"[neural-bridge] previous state unavailable ({type(exc).__name__})",
                    file=sys.stderr,
                )

        morph = morphology
        if not morph:
            if state == "speaking":
                morph = "morph-speech"
            elif state in ("compacting", "defragmenting") or "compact" in (tool_name or "").lower():
                morph = "morph-compacting"
            elif state == "tool_use":
                morph = get_tool_morphology(tool_name)
            elif state == "thinking":
                morph = "morph-thinking"
            elif state == "deliberation":
                morph = "morph-deliberation"
            else:
                morph = "morph-idle"

        cur_logs = logs if logs is not None else []
        cur_args = args or {}
        cur_reason = ""
        if reason is not None and str(reason).strip():
            cur_reason = str(reason).strip()
        elif isinstance(cur_args, dict) and (cur_args.get("reason") or cur_args.get("goal")):
            cur_reason = str(cur_args.get("reason") or cur_args.get("goal") or "").strip()
        elif state in ("deliberation", "thinking", "tool_use"):
            if time.time() - previous.get("timestamp", 0) <= 120.0:
                cur_reason = str(previous.get("reason") or "").strip()

        data = {
            "state": state,
            "tool_name": tool_name or "",
            "morphology": morph,
            "action": action or "",
            "reason": cur_reason,
            "amplitude": max(0.0, min(1.0, float(amplitude))),
            "command": command or "",
            "args": cur_args,
            "logs": cur_logs[-8:] if isinstance(cur_logs, list) else [str(cur_logs)],
            "exit_code": exit_code,
            "duration_ms": duration_ms,
            "status": status or ("running" if state in ("tool_use", "thinking", "deliberation") else "idle"),
            "timestamp": time.time()
        }
        saved_activity = agent_activity or previous.get("agent_activity")
        if isinstance(saved_activity, dict):
            data["agent_activity"] = saved_activity
        saved_feed = activity_feed if isinstance(activity_feed, list) else previous.get("activity_feed")
        if isinstance(saved_feed, list):
            data["activity_feed"] = [
                activity
                for activity in saved_feed[:ACTIVITY_FEED_LIMIT]
                if isinstance(activity, dict)
            ]

        tmp_file = f"{STATE_FILE}.tmp"
        with open(tmp_file, "w", encoding="utf-8") as f:
            json.dump(data, f)
        os.replace(tmp_file, STATE_FILE)
        return True
    except Exception as exc:
        print(
            f"[neural-bridge] state update failed ({type(exc).__name__})",
            file=sys.stderr,
        )
        return False

def get_neural_state():
    """Reads current neural state from shared memory with auto-expiration guard."""
    try:
        if os.path.exists(STATE_FILE):
            with open(STATE_FILE, "r", encoding="utf-8") as f:
                data = json.load(f)
                # Auto expire if state is older than 60 seconds to prevent stale states
                if time.time() - data.get("timestamp", 0) > 60.0:
                    idle_state = {
                        "state": "idle", "morphology": "morph-idle", "amplitude": 0.0,
                        "tool_name": "", "action": "", "reason": "", "command": "", "args": {}, "logs": [],
                        "exit_code": 0, "duration_ms": 0, "status": "idle", "timestamp": 0
                    }
                    if isinstance(data.get("agent_activity"), dict):
                        idle_state["agent_activity"] = data["agent_activity"]
                    if isinstance(data.get("activity_feed"), list):
                        idle_state["activity_feed"] = data["activity_feed"][:ACTIVITY_FEED_LIMIT]
                    return idle_state
                return data
    except Exception:
        pass
    return {
        "state": "idle", "morphology": "morph-idle", "amplitude": 0.0,
        "tool_name": "", "action": "", "reason": "", "command": "", "args": {}, "logs": [],
        "exit_code": 0, "duration_ms": 0, "status": "idle", "timestamp": 0, "activity_feed": []
    }
