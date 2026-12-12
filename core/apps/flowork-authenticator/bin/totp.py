"""Local TOTP generation and otpauth URI parsing."""

import base64
import binascii
import hashlib
import hmac
import re
import struct
import time
from urllib.parse import parse_qs, unquote, urlsplit


ALGORITHMS = {
    "SHA1": hashlib.sha1,
    "SHA256": hashlib.sha256,
    "SHA512": hashlib.sha512,
}
_BASE32_PATTERN = re.compile(r"^[A-Z2-7]+$")


def decode_secret(secret: str) -> bytes:
    normalized = re.sub(r"[\s-]", "", secret).upper().rstrip("=")
    if not normalized or not _BASE32_PATTERN.fullmatch(normalized):
        raise ValueError("Enter a valid Base32 setup key.")

    padded = normalized + "=" * (-len(normalized) % 8)
    try:
        decoded = base64.b32decode(padded, casefold=True)
    except binascii.Error as exc:
        raise ValueError("Enter a valid Base32 setup key.") from exc

    if len(decoded) < 10 or len(decoded) > 128:
        raise ValueError("The setup key must decode to 10-128 bytes.")
    return decoded


def normalize_secret(secret: str) -> str:
    decode_secret(secret)
    return re.sub(r"[\s-]", "", secret).upper().rstrip("=")


def generate_totp(
    secret: str,
    timestamp: float | None = None,
    algorithm: str = "SHA1",
    digits: int = 6,
    period: int = 30,
) -> str:
    if algorithm not in ALGORITHMS:
        raise ValueError("Unsupported TOTP algorithm.")
    if digits not in (6, 8):
        raise ValueError("TOTP codes must contain 6 or 8 digits.")
    if not isinstance(period, int) or not 15 <= period <= 120:
        raise ValueError("TOTP period must be between 15 and 120 seconds.")

    now = time.time() if timestamp is None else timestamp
    counter = int(now // period)
    if counter < 0:
        raise ValueError("Timestamp must not be negative.")

    digest = hmac.new(
        decode_secret(secret),
        struct.pack(">Q", counter),
        ALGORITHMS[algorithm],
    ).digest()
    offset = digest[-1] & 0x0F
    binary_code = struct.unpack(">I", digest[offset : offset + 4])[0] & 0x7FFFFFFF
    return str(binary_code % (10**digits)).zfill(digits)


def parse_otpauth_uri(uri: str) -> dict:
    if len(uri) > 4096:
        raise ValueError("The otpauth URI is longer than the supported limit.")
    try:
        parsed = urlsplit(uri.strip())
    except ValueError as exc:
        raise ValueError("Enter a valid otpauth://totp URI.") from exc

    if parsed.scheme != "otpauth" or parsed.netloc.lower() != "totp":
        raise ValueError("Only otpauth://totp URIs are supported.")

    query = parse_qs(parsed.query, keep_blank_values=True, strict_parsing=False)
    label = unquote(parsed.path.lstrip("/"))
    label_issuer, separator, account = label.partition(":")
    issuer = query.get("issuer", [label_issuer if separator else ""])[0].strip()
    account = (account if separator else label).strip()

    secret_values = query.get("secret", [])
    if len(secret_values) != 1 or not secret_values[0]:
        raise ValueError("The otpauth URI does not contain one setup key.")
    if not account:
        raise ValueError("The otpauth URI does not contain an account label.")

    algorithm = query.get("algorithm", ["SHA1"])[0].upper()
    if algorithm not in ALGORITHMS:
        raise ValueError("The otpauth URI uses an unsupported algorithm.")

    try:
        digits = int(query.get("digits", ["6"])[0])
        period = int(query.get("period", ["30"])[0])
    except ValueError as exc:
        raise ValueError("The otpauth URI has invalid code settings.") from exc

    if digits not in (6, 8) or not 15 <= period <= 120:
        raise ValueError("The otpauth URI has unsupported code settings.")

    return make_account(
        issuer or "Authenticator",
        account,
        secret_values[0],
        algorithm,
        digits,
        period,
    )


def make_account(
    issuer: str,
    account: str,
    secret: str,
    algorithm: str = "SHA1",
    digits: int = 6,
    period: int = 30,
) -> dict:
    issuer = issuer.strip()
    account = account.strip()
    if not issuer or len(issuer) > 100:
        raise ValueError("Issuer must contain 1-100 characters.")
    if not account or len(account) > 254:
        raise ValueError("Account label must contain 1-254 characters.")
    if algorithm not in ALGORITHMS:
        raise ValueError("Unsupported TOTP algorithm.")
    if digits not in (6, 8):
        raise ValueError("TOTP codes must contain 6 or 8 digits.")
    if not isinstance(period, int) or not 15 <= period <= 120:
        raise ValueError("TOTP period must be between 15 and 120 seconds.")

    return {
        "issuer": issuer,
        "account": account,
        "secret": normalize_secret(secret),
        "algorithm": algorithm,
        "digits": digits,
        "period": period,
    }
