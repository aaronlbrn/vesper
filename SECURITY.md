# Security Policy — Vesper

## Supported versions

Security fixes are released for the latest version of Vesper.

## Reporting a vulnerability

Please **do not** open a public GitHub issue for security vulnerabilities.

Instead, report it privately using GitHub Security Advisories:

- [Report a vulnerability on GitHub](https://github.com/aaronlbrn/vesper/security/advisories/new)

Include as much detail as you can (steps to reproduce, affected version, impact). You can expect an acknowledgement within a few days, and we will coordinate disclosure once a fix is ready.

## Security design notes

- **Encrypted credentials:** optional third-party API keys and OAuth tokens are encrypted at rest with Windows DPAPI (scoped to the current Windows user).
- **Signed updates:** auto-updates are verified with Minisign signatures before installation.
- **No silent execution on import:** importing a settings file shows every program path, launch argument, or watched folder it would add and asks for your explicit approval.
- **Local-only:** Vesper runs no remote server and exposes no network listening port (aside from the temporary localhost callback during Spotify OAuth sign-in).
