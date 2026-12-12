# F-Cleaner GUI

The desktop and dock entry open this GTK3 interface; the existing
`/opt/floworkos/bin/f-cleaner` CLI remains available for automation.

The interface does not clean anything on launch. The user must:

1. Select a mode and run its `--dry-run --json` analysis.
2. Review the reported aggregate estimate and the mode's cleanup scope.
3. Confirm both that VS Code work is saved and that permanent deletion is
   understood before the GUI runs the selected cleanup mode.

The full mode can remove Copilot/VS Code credentials, chat and agent session
data, screenshots, Trash contents, application caches, temporary files,
clipboard contents, selected system caches/logs, and request SSD TRIM. It also
stops VS Code. The Copilot/VS Code mode removes its dedicated state and cache,
screenshots, and Trash, and also stops VS Code. The engine reports totals, not
an item-by-item preview; the GUI discloses that limitation before execution.

The glass window uses the packaged copy of `Pictures/app.png` at
`/opt/floworkos/assets/flowork-power-confirm-background.png`.
