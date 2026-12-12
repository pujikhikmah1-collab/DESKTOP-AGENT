"""NetworkManager profile queries and actions."""

from dataclasses import dataclass
import subprocess


class NetworkManagerError(RuntimeError):
    """Raised when NetworkManager cannot complete a requested operation."""


@dataclass(frozen=True)
class ConnectionProfile:
    name: str
    uuid: str
    kind: str
    active: bool


def split_terse_row(line: str) -> list[str]:
    fields: list[str] = []
    current: list[str] = []
    escaped = False

    for character in line:
        if escaped:
            current.append(character)
            escaped = False
        elif character == "\\":
            escaped = True
        elif character == ":":
            fields.append("".join(current))
            current.clear()
        else:
            current.append(character)

    if escaped:
        current.append("\\")
    fields.append("".join(current))
    return fields


def parse_connections(
    profiles_output: str, active_output: str
) -> list[ConnectionProfile]:
    active_uuids = {
        row[0]
        for line in active_output.splitlines()
        if line
        for row in [split_terse_row(line)]
        if row and row[0]
    }
    profiles: list[ConnectionProfile] = []

    for line in profiles_output.splitlines():
        if not line:
            continue
        fields = split_terse_row(line)
        if len(fields) != 3:
            raise NetworkManagerError(
                "NetworkManager returned an unexpected connection profile."
            )
        name, uuid, kind = fields
        profiles.append(
            ConnectionProfile(name, uuid, kind, uuid in active_uuids)
        )

    return profiles


def run_nmcli(arguments: list[str]) -> str:
    try:
        result = subprocess.run(
            [
                "nmcli",
                "--terse",
                "--escape",
                "yes",
                "--wait",
                "15",
                *arguments,
            ],
            check=False,
            capture_output=True,
            text=True,
            timeout=20,
        )
    except FileNotFoundError as error:
        raise NetworkManagerError("The nmcli command is not installed.") from error
    except subprocess.TimeoutExpired as error:
        raise NetworkManagerError(
            "NetworkManager did not respond before the operation timed out."
        ) from error
    except OSError as error:
        raise NetworkManagerError(f"Could not run nmcli: {error}") from error

    if result.returncode != 0:
        message = result.stderr.strip() or "NetworkManager operation failed."
        raise NetworkManagerError(message)
    return result.stdout


def list_connections() -> list[ConnectionProfile]:
    profiles = run_nmcli(
        ["--fields", "NAME,UUID,TYPE", "connection", "show"]
    )
    active = run_nmcli(
        ["--fields", "UUID", "connection", "show", "--active"]
    )
    return parse_connections(profiles, active)


def activate_connection(uuid: str) -> None:
    run_nmcli(["connection", "up", "uuid", uuid])


def deactivate_connection(uuid: str) -> None:
    run_nmcli(["connection", "down", "uuid", uuid])


def delete_connection(uuid: str) -> None:
    run_nmcli(["connection", "delete", "uuid", uuid])
