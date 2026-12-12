---
name: duplex-voice-conductor-architecture
description: "Full-duplex conversational voice conductor with Silero VAD, native parec streaming, Faster-Whisper beam_size=5, and sub-5ms barge-in."
keywords:
  - voice
  - duplex
  - conductor
  - vad
  - speech
  - microphone
  - audio
  - bargein
  - interruption
  - transcribe
  - whisper
  - fasterwhisper
  - silero
  - parec
  - streaming
  - sound
  - socket
  - conduit
  - handsfree
---

# FLOWORK DUPLEX VOICE CONDUCTOR & BARGE-IN SPECIFICATION

## 1. Context & Activation Scope
Applies whenever capturing vocal audio from microphone, running hands-free speech queries via `/listen`, handling instant speech barge-in interruptions, or transcribing audio offline on Flowork OS.

## 2. Mandatory Behavioral Invariants
- **Native Audio Streaming via `parec`:** Audio capture MUST use native Linux `parec --rate=16000 --channels=1 --format=s16le` directly from PipeWire/PulseAudio. Never wrap PyAudio or PortAudio which cause ALSA underrun deadlocks.
- **Neural Silero VAD:** Voice activity detection runs per 32ms frame (512 samples) via Silero VAD. Human speech triggers at probability >= 0.5; microphone ambient noise (prob ~0.02) is strictly ignored.
- **Sub-5ms Instant Barge-In:** As soon as speech is detected, dispatch instant barge-in via `http://127.0.0.1:8998/barge_in` to silence Mr. Flow and active audio streams immediately.
- **Acoustic Pre-roll & Post-speech Silence:** Maintain a 320ms rolling pre-buffer so the first syllable is never clipped. Conclude speech when silence persists for >= 550ms.
- **Precision Transcription:** Speech transcription runs locally via `faster-whisper` (int8) with `beam_size=5`, `initial_prompt` for Indonesian vocabulary priming, and DC offset removal / peak normalization.
- **Conduit Turn Injection:** Transcribed text is seamlessly dispatched to `/tmp/flowork-neural-conduit-${USER}.sock` via `{"action": "send_prompt", "prompt": text}` for immediate autonomous execution.

## 3. Strict Prohibitions
- NEVER use buggy third-party wrappers like `RealtimeSTT` that deadlock over multi-process pipes or PortAudio callbacks.
- NEVER allow audio playback to continue playing over incoming user speech (always enforce instant barge-in).
- NEVER introduce external cloud dependencies for core STT transcription when offline faster-whisper is available.
- NEVER block the UI thread during microphone recording or model inference.
