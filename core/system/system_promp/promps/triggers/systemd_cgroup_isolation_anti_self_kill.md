# SYSTEMD CGROUP ISOLATION & ANTI-SELF-KILL INVARIANTS

## 1. Context & Activation Scope
Active when configuring, restarting, or authoring systemd user services, managing daemon lifecycles, or terminating system processes.

## 2. Mandatory Behavioral Invariants
- **Enforce `KillMode=process`**: All Flowork desktop services, HUDs, and background helpers must include `KillMode=process` in their `[Service]` definitions. This prevents `systemctl --user restart` from killing sibling agent brokers, language servers, or IDE processes in the shared cgroup slice.
- **Atomic Process Targeting**: Target processes solely by exact PID or specific service unit name.
- **Preserve Parent Agent Sessions**: Ensure child background tasks and spawned subshells run detached (`start_new_session=True`) so signals do not cascade upward to the calling agent environment.

## 3. Strict Prohibitions
- Never run blanket commands like `pkill -f python` or `killall` that risk matching parent IDE or agent runtimes.
- Never omit `KillMode=process` in user service definitions.
- Never restart user services without verifying cgroup process containment.
