"""PulseAudio-compatible device and stream controls."""

from dataclasses import dataclass
import json
import subprocess
from typing import Any


class AudioError(RuntimeError):
    """Raised when the audio server cannot complete a requested operation."""


@dataclass(frozen=True)
class AudioState:
    sinks: list[dict[str, Any]]
    sources: list[dict[str, Any]]
    playback_streams: list[dict[str, Any]]
    recording_streams: list[dict[str, Any]]
    default_sink: str
    default_source: str


def parse_object_list(output: str, resource: str) -> list[dict[str, Any]]:
    try:
        objects = json.loads(output)
    except json.JSONDecodeError as error:
        raise AudioError(f"The audio server returned invalid {resource} data.") from error
    if not isinstance(objects, list) or any(
        not isinstance(item, dict) for item in objects
    ):
        raise AudioError(f"The audio server returned an unexpected {resource} list.")
    return objects


def volume_percent(item: dict[str, Any]) -> int:
    channels = item.get("volume")
    if not isinstance(channels, dict):
        raise AudioError("The audio server did not report a volume level.")

    percentages: list[float] = []
    for channel in channels.values():
        if not isinstance(channel, dict):
            continue
        text = channel.get("value_percent")
        if isinstance(text, str) and text.endswith("%"):
            try:
                percentages.append(float(text[:-1]))
                continue
            except ValueError:
                pass
        value = channel.get("value")
        if isinstance(value, (int, float)):
            percentages.append(float(value) * 100 / 65536)

    if not percentages:
        raise AudioError("The audio server returned no readable channel volume.")
    return round(sum(percentages) / len(percentages))


def is_monitor_source(source: dict[str, Any]) -> bool:
    properties = source.get("properties")
    device_class = properties.get("device.class") if isinstance(properties, dict) else ""
    return device_class == "monitor" or str(source.get("name", "")).endswith(".monitor")


class AudioController:
    def snapshot(self) -> AudioState:
        sinks = self._list("sinks")
        sources = self._list("sources")
        playback_streams = self._list("sink-inputs")
        recording_streams = self._list("source-outputs")
        return AudioState(
            sinks=sinks,
            sources=[source for source in sources if not is_monitor_source(source)],
            playback_streams=playback_streams,
            recording_streams=recording_streams,
            default_sink=self._default_device("sink"),
            default_source=self._default_device("source"),
        )

    def set_device_volume(self, direction: str, name: str, percentage: int) -> None:
        kind = self._device_kind(direction)
        self._validate_name(name)
        self._set_volume(f"{kind}-volume", name, percentage)

    def set_stream_volume(self, direction: str, index: int, percentage: int) -> None:
        kind = self._stream_kind(direction)
        self._validate_index(index)
        self._set_volume(f"{kind}-volume", str(index), percentage)

    def set_device_mute(self, direction: str, name: str, muted: bool) -> None:
        kind = self._device_kind(direction)
        self._validate_name(name)
        self._run(
            [f"set-{kind}-mute", name, "1" if muted else "0"]
        )

    def set_stream_mute(self, direction: str, index: int, muted: bool) -> None:
        kind = self._stream_kind(direction)
        self._validate_index(index)
        self._run(
            [f"set-{kind}-mute", str(index), "1" if muted else "0"]
        )

    def set_default_device(self, direction: str, name: str) -> None:
        kind = self._device_kind(direction)
        self._validate_name(name)
        self._run([f"set-default-{kind}", name])

    def set_device_port(self, direction: str, name: str, port: str) -> None:
        kind = self._device_kind(direction)
        self._validate_name(name)
        self._validate_name(port)
        self._run([f"set-{kind}-port", name, port])

    def move_stream(self, direction: str, index: int, device_name: str) -> None:
        kind = self._stream_kind(direction)
        self._validate_index(index)
        self._validate_name(device_name)
        self._run([f"move-{kind}", str(index), device_name])

    def _list(self, resource: str) -> list[dict[str, Any]]:
        output = self._run(["-f", "json", "list", resource])
        return parse_object_list(output, resource)

    def _default_device(self, kind: str) -> str:
        output = self._run([f"get-default-{kind}"]).strip()
        if not output:
            raise AudioError(f"The audio server did not report a default {kind}.")
        return output

    def _set_volume(self, kind: str, identifier: str, percentage: int) -> None:
        if not isinstance(percentage, int) or not 0 <= percentage <= 150:
            raise AudioError("Volume must be between 0% and 150%.")
        self._run([f"set-{kind}", identifier, f"{percentage}%"])

    @staticmethod
    def _device_kind(direction: str) -> str:
        if direction == "output":
            return "sink"
        if direction == "input":
            return "source"
        raise AudioError(f"Unknown audio device direction: {direction}")

    @staticmethod
    def _stream_kind(direction: str) -> str:
        if direction == "playback":
            return "sink-input"
        if direction == "recording":
            return "source-output"
        raise AudioError(f"Unknown audio stream direction: {direction}")

    @staticmethod
    def _validate_name(value: str) -> None:
        if not value or "\0" in value:
            raise AudioError("The audio device name is invalid.")

    @staticmethod
    def _validate_index(index: int) -> None:
        if not isinstance(index, int) or index < 0:
            raise AudioError("The audio stream identifier is invalid.")

    @staticmethod
    def _run(arguments: list[str]) -> str:
        try:
            result = subprocess.run(
                ["pactl", *arguments],
                check=False,
                capture_output=True,
                text=True,
                timeout=4,
            )
        except FileNotFoundError as error:
            raise AudioError("The pactl audio control command is not installed.") from error
        except subprocess.TimeoutExpired as error:
            raise AudioError("The audio server did not respond in time.") from error
        except OSError as error:
            raise AudioError(f"Could not run pactl: {error}") from error

        if result.returncode != 0:
            message = result.stderr.strip() or "The audio operation failed."
            raise AudioError(message)
        return result.stdout
