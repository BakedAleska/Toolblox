---
title: Security policy
description: How to check a download is genuine, how Toolblox protects your sessions, and how to report a vulnerability.
updated: December 29, 2026
---

This policy covers both apps: Toolblox, which has an account manager, and Toolblox Sparrow, which
doesn't.

### Verify a download

The apps don't have a paid Windows code-signing certificate, and macOS builds are ad-hoc signed but
not notarized by Apple. Both systems show a warning the first time an app opens. On macOS, select
**Done**, then open **System Settings → Privacy & Security** and select **Open Anyway**. Before
running a download:

1. Download the apps only from the [download section](/#download) of this website. Its buttons link
   to the official GitHub release.
2. Compare the file's SHA-256 digest with the one published in the release notes. On Windows, in
   PowerShell, for the app you downloaded:

   ```
   Get-FileHash .\Toolblox-Sparrow-Setup.exe
   Get-FileHash .\Toolblox-Setup.exe
   ```

   On macOS, in Terminal:

   ```
   shasum -a 256 ~/Downloads/Toolblox-Sparrow.dmg
   shasum -a 256 ~/Downloads/Toolblox.dmg
   ```

3. If the digests don't match, or the release has no digest, don't run the file.

Scanning the file with an antivirus service such as [VirusTotal](https://www.virustotal.com) is
supporting evidence, not a guarantee. Installed copies also verify a signed update manifest and the
signature of every update before the main interface opens. Development builds aren't releases.

### How sessions are protected

Toolblox Sparrow has no sign-in and never handles a Roblox session. The code that signs in, stores
sessions, and contacts Roblox isn't compiled into it.

Toolblox stores Roblox sessions in Windows Credential Manager or the macOS login Keychain. Sessions
never reach the app's interface, widgets, logs, account files, or error messages, and Toolblox has
no server or telemetry that could receive them. Accounts are added through Roblox's own sign-in
page, so Toolblox never sees a password.

### Report a vulnerability

Don't open a public issue for an unpatched vulnerability involving sessions, updates, widget
isolation, or running code. Contact the repository owner privately through
[GitHub](https://github.com/BakedAleska). Include the affected app, version, platform, steps to
reproduce, and expected impact. Remove Roblox sessions, authentication tickets, and personal data
from every report.
