# Security

**Please do not open a public issue for a security problem.** Use **Report a vulnerability** on the [Security](../../security/advisories/new) page of this repository. Only the maintainer sees it.

Say what you found and how to reproduce it. Do not include a real `planner.db`.

Only the latest release gets fixes.

## What the app does

- Your data stays in one file on your computer. It is not encrypted by the app: use the disk encryption of your system.
- The app goes online only to ask GitHub for the latest release and, when you choose to update, to download it over HTTPS.
- An update is installed only if it comes from the releases of this repository and matches the SHA-256 sum published with it. The releases are not signed with an Apple or Microsoft certificate.
- The MCP server has no network access and no tools that delete or archive.
