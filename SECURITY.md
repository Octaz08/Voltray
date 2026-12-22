# Security

## Reporting a problem

Please don't open a public issue for a security problem. Use
[**Report a vulnerability**](https://github.com/Octaz08/voltray/security/advisories/new)
instead: only the maintainer sees it.

What helps: the version (at the bottom of the right-click menu), what an attacker could do, and how to
see it happen.

Fixes go in the latest version only. Older versions aren't patched.

## What to expect from Voltray

- It runs as you, never as administrator, and opens no network port.
- It only goes online if you turn on updates, and only to GitHub. A download runs only if its size and
  SHA-256 match what GitHub lists for the release.
- It only reads your devices.
- It isn't code-signed yet, so Windows SmartScreen warns the first time. Download it only from this
  repository's [releases](https://github.com/Octaz08/voltray/releases/latest); GitHub shows
  the SHA-256 of each file there.

The details are in [app/README.md](app/README.md#security).
