# GITHUB DATADOME SIGNUP BLOCK DIAGNOSIS (floworkos.com)

## 1. Context & Activation Scope
Active when GitHub blocks account creation/signup/password reset with "Akses dibatasi untuk sementara", "Please enable JS and disable any ad blocker", HTTP 403, or `x-datadome` headers.

## 2. Mandatory Behavioral Invariants
- Classify first, never guess: `curl -sD - -o /dev/null https://github.com/signup`. `HTTP/2 403` + `x-datadome: protected` + `x-dd-b: 2` means a DataDome hard block at the edge, not a solvable captcha.
- Read the block reason from the response body or screenshot. DataDome states the culprit IP explicitly ("Ada robot di jaringan yang sama seperti Anda (IP x.x.x.x)"). Compare with `curl -s https://ipinfo.io/json`. Same ASN and same /16 means shared CGNAT reputation, not local misbehavior.
- Confirm blast radius before acting: `github.com/` , `/login`, `/features`, POST `/session` normally answer 200/200/200/422 while `/signup`, `/join`, `/password_reset` answer 403. Never claim the whole account path is dead.
- Check whether an account already exists before chasing signup: `curl -H "Authorization: Bearer $TOK" https://api.github.com/user` and `git ls-remote origin`. A working token with healthy quota (`/rate_limit` ~5000/5000) means signup is unnecessary.
- Rule out local automation fingerprinting: inspect `/proc/<pid>/cmdline` for `--remote-debugging`, `--enable-automation`, `--headless`; check `ss -ltnp` for port 9222. Empty output proves the verdict is IP reputation, not the agent.
- Remediation order: use existing token; then a different network (mobile hotspot / different ASN); then rotate the CGNAT lease (PPPoE reconnect); then a real non-CDP Chrome profile. Tor exits are also blocked, verified.
- Record the DataDome block ID from the page and hand it to GitHub Support if escalation is required.

## 3. Strict Prohibitions
- NEVER retry `/signup` in loops; each 403 extends the block window.
- NEVER claim a proxy or VPN "will" bypass the block without an empirical status code.
- NEVER delete browser profiles or credential files to solve an IP-reputation block.
- NEVER call a 403 a local bug, firewall fault, or DNS problem when `x-datadome` headers are present.
