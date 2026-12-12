"""Password-encrypted local storage for authenticator accounts."""

import base64
import binascii
import json
import os
import secrets
import stat
import tempfile
import uuid
from pathlib import Path

from cryptography.exceptions import InvalidTag
from cryptography.hazmat.primitives.ciphers.aead import AESGCM
from cryptography.hazmat.primitives.kdf.scrypt import Scrypt

from totp import make_account


FORMAT_VERSION = 1
KDF_N = 1 << 15
KDF_R = 8
KDF_P = 1
SALT_LENGTH = 16
NONCE_LENGTH = 12
MAX_VAULT_BYTES = 2 * 1024 * 1024
MAX_ACCOUNTS = 500
AAD = b"flowork-authenticator-v1"


class VaultError(Exception):
    """Raised when a vault is unavailable, invalid, or cannot be saved."""


def default_vault_path() -> Path:
    return Path.home() / ".local" / "share" / "flowork-authenticator" / "vault.json"


def _derive_key(passphrase: str, salt: bytes) -> bytearray:
    if not passphrase:
        raise VaultError("Master password cannot be empty.")
    if len(passphrase) > 1024:
        raise VaultError("Master password is longer than the supported limit.")
    kdf = Scrypt(
        salt=salt,
        length=32,
        n=KDF_N,
        r=KDF_R,
        p=KDF_P,
    )
    return bytearray(kdf.derive(passphrase.encode("utf-8")))


def _b64encode(value: bytes) -> str:
    return base64.b64encode(value).decode("ascii")


def _b64decode(value: object, field: str) -> bytes:
    if not isinstance(value, str):
        raise VaultError(f"Vault {field} is invalid.")
    try:
        return base64.b64decode(value, validate=True)
    except (ValueError, binascii.Error) as exc:
        raise VaultError(f"Vault {field} is invalid.") from exc


def _ensure_private_directory(directory: Path) -> None:
    try:
        directory.mkdir(mode=0o700, parents=True, exist_ok=True)
        info = directory.lstat()
        if not stat.S_ISDIR(info.st_mode) or info.st_uid != os.getuid():
            raise VaultError("The vault directory is not owned by this user.")
        os.chmod(directory, 0o700)
    except OSError as exc:
        raise VaultError("Could not secure the vault directory.") from exc


def _read_vault_file(path: Path) -> bytes:
    flags = os.O_RDONLY
    if hasattr(os, "O_NOFOLLOW"):
        flags |= os.O_NOFOLLOW
    try:
        fd = os.open(path, flags)
    except OSError as exc:
        raise VaultError("Could not open the vault file.") from exc

    try:
        info = os.fstat(fd)
        if not stat.S_ISREG(info.st_mode) or info.st_uid != os.getuid():
            raise VaultError("The vault file is not a regular file owned by this user.")
        if info.st_size > MAX_VAULT_BYTES:
            raise VaultError("The vault file is larger than the supported limit.")
        os.fchmod(fd, 0o600)
        chunks = []
        total = 0
        while True:
            chunk = os.read(fd, 65536)
            if not chunk:
                break
            total += len(chunk)
            if total > MAX_VAULT_BYTES:
                raise VaultError("The vault file is larger than the supported limit.")
            chunks.append(chunk)
        return b"".join(chunks)
    except OSError as exc:
        raise VaultError("Could not read the vault file.") from exc
    finally:
        os.close(fd)


def _write_vault_file(path: Path, data: bytes) -> None:
    _ensure_private_directory(path.parent)
    fd = -1
    temporary_path = None
    try:
        fd, temporary_name = tempfile.mkstemp(prefix=".vault-", dir=path.parent)
        temporary_path = Path(temporary_name)
        os.fchmod(fd, 0o600)
        with os.fdopen(fd, "wb") as stream:
            fd = -1
            stream.write(data)
            stream.flush()
            os.fsync(stream.fileno())
        os.replace(temporary_path, path)
        directory_fd = os.open(path.parent, os.O_RDONLY | getattr(os, "O_DIRECTORY", 0))
        try:
            os.fsync(directory_fd)
        finally:
            os.close(directory_fd)
    except OSError as exc:
        raise VaultError("Could not save the encrypted vault.") from exc
    finally:
        if fd >= 0:
            os.close(fd)
        if temporary_path is not None:
            temporary_path.unlink(missing_ok=True)


def _validate_account(record: object) -> dict:
    if not isinstance(record, dict):
        raise VaultError("An account entry in the vault is invalid.")
    try:
        account = make_account(
            record["issuer"],
            record["account"],
            record["secret"],
            record["algorithm"],
            record["digits"],
            record["period"],
        )
        account_id = str(uuid.UUID(record["id"]))
    except (KeyError, TypeError, ValueError, AttributeError) as exc:
        raise VaultError("An account entry in the vault is invalid.") from exc
    account["id"] = account_id
    return account


class Vault:
    def __init__(
        self,
        path: Path,
        key: bytearray,
        salt: bytes,
        accounts: list[dict],
    ):
        self.path = Path(path)
        self._key = key
        self._salt = salt
        self._accounts = accounts

    @classmethod
    def exists(cls, path: Path | None = None) -> bool:
        target = Path(path) if path is not None else default_vault_path()
        return target.exists() or target.is_symlink()

    @classmethod
    def create(cls, passphrase: str, path: Path | None = None) -> "Vault":
        target = Path(path) if path is not None else default_vault_path()
        _ensure_private_directory(target.parent)
        if target.exists() or target.is_symlink():
            raise VaultError("A vault already exists at this location.")

        salt = secrets.token_bytes(SALT_LENGTH)
        key = _derive_key(passphrase, salt)
        vault = cls(target, key, salt, [])
        try:
            vault.save()
        except VaultError:
            vault.close()
            raise
        return vault

    @classmethod
    def unlock(cls, passphrase: str, path: Path | None = None) -> "Vault":
        target = Path(path) if path is not None else default_vault_path()
        if target.is_symlink():
            raise VaultError("The vault file must not be a symbolic link.")
        raw = _read_vault_file(target)
        try:
            container = json.loads(raw.decode("utf-8"))
            if not isinstance(container, dict):
                raise VaultError("The vault file format is invalid.")
            if (
                container.get("version") != FORMAT_VERSION
                or container.get("kdf") != "scrypt"
                or container.get("n") != KDF_N
                or container.get("r") != KDF_R
                or container.get("p") != KDF_P
            ):
                raise VaultError("The vault uses an unsupported format.")

            salt = _b64decode(container.get("salt"), "salt")
            nonce = _b64decode(container.get("nonce"), "nonce")
            ciphertext = _b64decode(container.get("ciphertext"), "encrypted data")
            if len(salt) != SALT_LENGTH or len(nonce) != NONCE_LENGTH:
                raise VaultError("Vault encryption metadata is invalid.")

            key = _derive_key(passphrase, salt)
            try:
                plaintext = bytearray(
                    AESGCM(bytes(key)).decrypt(nonce, ciphertext, AAD)
                )
            except (InvalidTag, ValueError) as exc:
                key[:] = b"\0" * len(key)
                raise VaultError("Wrong master password or damaged vault.") from exc

            try:
                payload = json.loads(plaintext.decode("utf-8"))
            except (UnicodeDecodeError, json.JSONDecodeError) as exc:
                key[:] = b"\0" * len(key)
                raise VaultError("The decrypted vault contents are invalid.") from exc
            finally:
                plaintext[:] = b"\0" * len(plaintext)

            records = payload.get("accounts") if isinstance(payload, dict) else None
            if not isinstance(records, list) or len(records) > MAX_ACCOUNTS:
                key[:] = b"\0" * len(key)
                raise VaultError("The vault account list is invalid.")
            try:
                accounts = [_validate_account(record) for record in records]
            except VaultError:
                key[:] = b"\0" * len(key)
                raise
            return cls(target, key, salt, accounts)
        except (UnicodeDecodeError, json.JSONDecodeError) as exc:
            raise VaultError("The vault file format is invalid.") from exc

    def accounts(self) -> list[dict]:
        self._ensure_open()
        return [dict(account) for account in self._accounts]

    def add_account(self, account: dict) -> None:
        self._ensure_open()
        if len(self._accounts) >= MAX_ACCOUNTS:
            raise VaultError("The vault has reached its account limit.")
        record = dict(account)
        record["id"] = str(uuid.uuid4())
        validated = _validate_account(record)
        if any(existing["id"] == validated["id"] for existing in self._accounts):
            raise VaultError("An account with this identifier already exists.")
        self._accounts.append(validated)
        try:
            self.save()
        except VaultError:
            self._accounts.pop()
            raise

    def remove_account(self, account_id: str) -> None:
        self._ensure_open()
        updated = [account for account in self._accounts if account["id"] != account_id]
        if len(updated) == len(self._accounts):
            raise VaultError("The selected account no longer exists.")
        previous = self._accounts
        self._accounts = updated
        try:
            self.save()
        except VaultError:
            self._accounts = previous
            raise

    def save(self) -> None:
        self._ensure_open()
        nonce = secrets.token_bytes(NONCE_LENGTH)
        payload = json.dumps(
            {"accounts": self._accounts},
            ensure_ascii=False,
            separators=(",", ":"),
        ).encode("utf-8")
        ciphertext = AESGCM(bytes(self._key)).encrypt(nonce, payload, AAD)
        container = {
            "version": FORMAT_VERSION,
            "kdf": "scrypt",
            "n": KDF_N,
            "r": KDF_R,
            "p": KDF_P,
            "salt": _b64encode(self._salt),
            "nonce": _b64encode(nonce),
            "ciphertext": _b64encode(ciphertext),
        }
        serialized = json.dumps(container, separators=(",", ":")).encode("utf-8")
        if len(serialized) > MAX_VAULT_BYTES:
            raise VaultError("The encrypted vault exceeds the supported size.")
        _write_vault_file(self.path, serialized)

    def close(self) -> None:
        if self._key:
            self._key[:] = b"\0" * len(self._key)
        self._accounts.clear()

    def _ensure_open(self) -> None:
        if not any(self._key):
            raise VaultError("The vault is locked.")
