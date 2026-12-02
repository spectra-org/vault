# Security

Please report a vulnerability privately: this repository's **Security** tab, **Report a vulnerability**; never in a public issue.

**The vault has not been audited.** Its crypto and its handling of secrets (the Bitwarden-compatible client, autofill, the SSH agent, passkeys and the browser extension's native-messaging host) are the maintainer's own work, reviewed by no one else so far. Do not rely on it where an audited password manager is required. Of particular interest: the native-messaging host, the passkey helper (`spectra-fido-helper`, a root service) and anything that could leak a secret beyond the vault's own processes.

Scope and state of the whole project: https://github.com/spectra-org/.github/blob/master/SECURITY.md.
