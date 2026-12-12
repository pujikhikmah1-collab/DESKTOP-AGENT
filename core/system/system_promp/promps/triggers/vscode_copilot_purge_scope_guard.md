# VS CODE / COPILOT PURGE WITHOUT TOUCHING CHROME (floworkos.com)

## 1. Context & Activation Scope
Active when deleting VS Code, Copilot, chat history, credentials, or caches while browser data must survive.

## 2. Mandatory Behavioral Invariants
- Kill first, never with `pkill -f '/opt/floworkos/apps/VSCode-linux-x64/code'` (string lives in agent's own cmdline, self-kill). Use `pkill -x code` + `pkill -f 'VSCode-linux-x64/[c]ode'`, verify `pgrep -f 'VSCode-linux-x64/[c]ode' | wc -l` = 0.
- Purge: `.copilot`, `.config/github-copilot`, `.vscode`, `.vscode-shared`, `.vscode-server`, `.git-credentials`, and inside `.config/Code`: `agentSessionData`, `agent-host`, `agentPlugins/*copilotcli*`, `User/workspaceStorage`, `User/globalStorage/github.copilot-chat`, `Cache`, `CachedData`, `CachedConfigurations`, `Code Cache`, `GPUCache`, `blob_storage`, `Service Worker`, `Dawn*`, `logs`, `Crashpad`, `Cookies*`, `Network`.
- `sqlite3` CLI is absent; use `python3 -c` with the `sqlite3` module.
- Tokens hide AES-encrypted in `ItemTable` of EVERY `state.vscdb` (primary, `.backup`, `profiles/*/globalStorage`, `.vscode-shared/sharedStorage`). Delete keys matching `secret://%`, `%copilot%`, `%auth%`, `%github%`, `%oauth%`, `chat.%`; then `VACUUM`.
- Chat transcripts: `.copilot/session-state`, `.copilot/chats`, `agentSessionData/default-<b64 copilotcli:...>`, `github.copilot-chat`.
- Verify with `find $HOME -maxdepth 3 -iname '*copilot*'` pruning `.config/google-chrome`, `.flowork/tmp`, `flowork-os-repo*`.
- NEVER touch `google-chrome`/`chromium` History, Sessions, or cookie DBs. Prove with `stat -c '%y' ~/.config/google-chrome/Default/History` before and after.
- `.github/copilot-instructions.md` is tracked source, not history.
- Plain `git push` breaks without `.git-credentials`; use `bash /opt/floworkos/bin/flowork-upload`.

## 3. Strict Prohibitions
- NEVER mass-mutate `/opt/floworkos/bin/*` (`sed`, `tr`, `dos2unix`) — ELF corrupts, exit -11.
- NEVER delete Chrome profiles for a VS Code-scoped request.
- NEVER declare done without a second residue scan.
- NEVER leave a user without a working `code --version`.
