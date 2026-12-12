# Flowork Rust Vocal Master

The second desktop menu launches a Rust batch processor that enhances each
selected audio track independently. It uses FFmpeg and FFprobe for analysis,
vocal/bass-oriented EQ and dynamics, and two-pass loudness normalization to
-14 LUFS / -1.3 dBTP. Output is WAV, 48 kHz, 24-bit; source files are preserved.
The current preset boosts the 90 Hz bass shelf by 12.5 dB and the 2.8 kHz
vocal-presence range by 11.5 dB after compression. These are broad tonal changes
to the complete mix, not separate vocal or bass stems.

With no command-line arguments, the program opens a multi-file chooser and
creates a unique batch folder under `~/Music/Flowork_Mixes`. The CLI accepts
multiple input paths and an optional `--output-dir`. Formats are limited by the
installed FFmpeg build. Zenity is required for the desktop chooser and progress
window.

This processor does not modify audio fingerprints or attempt to evade
identification systems.
