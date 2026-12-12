# Flowork Shutdown Timer

Native Rust GTK 3 application and detached timer worker for Flowork OS.

The setup and active-timer views use the shared
`/opt/floworkos/assets/flowork-glass-background.png` artwork with translucent
cool-neutral panels, fine white borders, and restrained teal actions. The
non-resizable window opens centered; its red artwork control closes the
window. No separate close or minimize button is drawn over the artwork.

The GUI starts with **Shutdown** selected. Closing the window does not stop an
armed countdown. Reopening the app reads
`/run/user/<uid>/flowork_power_timer.json` and resumes the countdown display.
Immediate Shutdown and Restart requests from the desktop power menu first open
a centered, animated glass confirmation popup using the supplied `app.png`
artwork. Canceling or closing it does not run the power command; only the
confirm action allows the menu launcher to continue. The popup artwork is
packaged as `/opt/floworkos/assets/flowork-power-confirm-background.png`.

The worker accepts `--daemon <target_timestamp> <action>`; `--abort` requests
cancellation. The confirmation UI accepts `--confirm shutdown` or
`--confirm restart`.

Build and test from the repository root:

```sh
cargo test --manifest-path core/engine/shutdown_timer/Cargo.toml
cargo build --release --manifest-path core/engine/shutdown_timer/Cargo.toml
```

Power actions are issued only by an armed timer reaching its target. Tests do
not invoke `systemctl` or start a countdown.
