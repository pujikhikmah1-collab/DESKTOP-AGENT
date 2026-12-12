# Flowork Volume

Flowork Volume is the glass-style desktop interface for PipeWire and
PulseAudio-compatible audio controls. Its Playback and Recording tabs manage
active application streams; Output Devices and Input Devices manage hardware
levels, mute state, default devices, and available ports.
Each list keeps a visible vertical scrollbar so long stream and device lists
can be browsed without changing the window size.

The app uses the shared artwork at
`/opt/floworkos/assets/flowork-glass-background.png`. It scales the image to
the **1066×662 px** window and maps the red close control in the artwork to the
window action; it does not draw a second visible close button. Escape also
closes the window.

All playback, recording, and device-level controls are provided in this app.
The Flowork dock's Volume action opens this app; the legacy mixer is not used.

Run the focused tests with:

```bash
PYTHONPATH=bin python3 -m unittest discover -s tests
```

Check the UI and audio backend without opening a desktop window with:

```bash
QT_QPA_PLATFORM=offscreen /usr/bin/python3 bin/app.py --check-health
```
