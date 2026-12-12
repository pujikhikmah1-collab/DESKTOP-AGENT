# Randomized Music Compilation Menus

## Context & Activation Scope
Apply only when implementing or operating desktop Menu 8 or Menu 9 randomized 15-track music workflows.

## Mandatory Behavioral Invariants
- Derive uppercase titles from filename stems and keep track order consistent with displayed timeline ranges.
- Menu 8 must use Node 07, verify 3840x2160 video and chapter count, and create its tracklist.
- Menu 9 must create only a 48 kHz stereo PCM 16-bit WAV and 3840x2160 PNG; do not invoke Node 07.
- Scope temporary render data and register its patterns with F-Cleaner.

## Strict Prohibitions
- Do not overwrite any existing WAV, PNG, MP4, or tracklist without explicit confirmation.
- Do not render user media as part of tests; use synthetic assets.
