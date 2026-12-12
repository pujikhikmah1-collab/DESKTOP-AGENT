# Flowork Authenticator

Flowork Authenticator generates TOTP verification codes from a local,
password-encrypted vault. It does not connect to Google or any other service,
and does not sync setup keys to the cloud.

## Use

1. Launch **Flowork Authenticator** from the Flowork application menu.
2. Create a strong master password. It cannot be recovered if forgotten.
3. In the account's security settings, add an authenticator app and enter the
   displayed setup key, or paste an `otpauth://totp/...` URI.
4. Save recovery codes separately, offline, before relying on the authenticator.

The vault is stored at
`~/.local/share/flowork-authenticator/vault.json`, encrypted with scrypt and
AES-256-GCM, and restricted to the current user. The app locks after five
minutes of inactivity. Copied codes are cleared from the clipboard after
20 seconds when the clipboard still contains that code. Clipboard managers
may keep their own history, so avoid copying codes on shared devices.

Back up the encrypted vault file to offline storage if needed. A backup still
requires the master password; losing that password means losing access to its
accounts. The app cannot recover an account's setup key or replace the
service's recovery codes.

Prefer passkeys where available and keep more than one recovery method for
important accounts. Do not send setup keys, authenticator QR codes, or recovery
codes to anyone.
