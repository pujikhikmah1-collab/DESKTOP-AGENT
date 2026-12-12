# STEM SPLIT & VOCAL ISOLATION

## 1. Context & Activation Scope
Triggered when separating vocals and music with desktop Menu 3 (`Pisah Vokal & Musik`) or the `split-stem` action.

## 2. Mandatory Behavioral Invariants
- **Backend**: Menu 3 runs the existing asynchronous `flowork-transformer split-stem` action with cached `htdemucs` from `/opt/floworkos/runtime/models/huggingface/hub`.
- **Offline Safety**: Load `hf://adefossez/htdemucs` with Hugging Face offline mode enabled. Never download a model during a split; report a clear error if the local checkpoint is unavailable.
- **Output Files**: Save 24-bit WAV stems as `vocals.wav` and `instrumental.wav` in a new `<source>_stems` folder beside the selected audio. Use a numbered folder if that name already exists; never overwrite existing stem files.
- **Progress & Completion**: Stream real model/chunk progress to the desktop HUD. After success, open the output folder and notify with its absolute path and both filenames; report if the folder opener fails.
- **Responsiveness**: Keep file selection, confirmation, model inference, and progress on the existing asynchronous `ToolActionRunner`; never block the GUI thread.

## 3. Strict Prohibitions
- NEVER describe phase cancellation or band-pass filtering as neural vocal isolation.
- NEVER use the removed legacy silence-based playlist splitter for vocal/music separation.
- NEVER block the GUI thread while processing audio.
- NEVER report guessed percentages; derive progress from Demucs model/chunk callbacks.
