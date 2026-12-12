# LAPTOP HARDWARE & OTA STABILITY INVARIANTS

## 1. Context & Activation Scope
Triggered when diagnosing or modifying laptop installations, display manager autologin, X11 touchpad drivers, compositor startup, or OTA synchronization policies.

## 2. Mandatory Behavioral Invariants
- **Preserve User Autologin:** OTA update systems (`flowork-update`, `flowork_sync_policy.py`, `flowork-manifest-gen`) MUST exclude `/etc/lightdm/lightdm.conf`. Calamares installs a custom user account; overwriting `lightdm.conf` with default live credentials causes autologin failure and a blank screen.
- **Universal Laptop Input:** Laptop touchpads require `/etc/X11/xorg.conf.d/40-touchpad.conf` with `Driver "libinput"` specifying `Tapping`, `NaturalScrolling`, and `ClickMethod "clickfinger"`. In user sessions, `flowork-session.sh` must verify pointer tap properties via `xfconf-query`.
- **AMD & ASUS Laptop Touchpad Resilience:** On AMD Ryzen laptops (e.g. ASUS TUF FA506), I2C touchpads (`ASUF1203`, `ITE5570`) depend on AMD GPIO (`AMDI0030`), requiring `CONFIG_PINCTRL_AMD=y`. Bootloaders (GRUB `/etc/default/grub`, Calamares, and ISO boot-skeleton) MUST include `i8042.nopnp=1 i8042.reset=1` so the PS/2 AUX fallback port is probed even when ACPI PNP declares it disabled.
- **Compositor Fault Tolerance:** `flowork-compositor` must execute an automatic fallback to `/usr/bin/picom --backend xrender` if OpenGL/GLX fails on integrated Intel Iris or AMD Radeon graphics.

## 3. Strict Prohibitions
- NEVER include `/etc/lightdm/lightdm.conf` in OTA manifest deltas or overwrite it during system updates.
- NEVER leave X11 touchpad configuration absent from `/etc/X11/xorg.conf.d/`.
- NEVER launch GLX compositing without a fault-tolerant XRender fallback.
