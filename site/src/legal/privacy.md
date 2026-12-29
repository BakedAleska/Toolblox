---
title: Privacy policy
description: What Toolblox and Toolblox Sparrow store, where it's stored, and every service they connect to.
updated: December 29, 2026
---

Toolblox and Toolblox Sparrow are separate desktop apps that run on your device. Toolblox has an
account manager. Toolblox Sparrow doesn't. Neither has its own user accounts, servers, analytics, or
telemetry, and the project doesn't collect, sell, or share personal information.

### Data Toolblox stores on this device

| Data | Where it's stored |
| --- | --- |
| Roblox sessions | Windows Credential Manager or the macOS login Keychain |
| Account names, user IDs, avatar links, and notes | The Toolblox data folder |
| Settings, custom theme, recent places, and widget data | The Toolblox data folder |
| Diagnostic log | The Toolblox data folder, with sessions, join tickets, and launch links removed |

The data folder is `%LOCALAPPDATA%\Toolblox` on Windows and
`~/Library/Application Support/Toolblox` on macOS. Uninstalling keeps it. To erase everything,
remove each account in Toolblox, which also deletes its stored session, then delete the folder.

### Data Toolblox Sparrow stores on this device

| Data | Where it's stored |
| --- | --- |
| Settings, custom theme, and widget data | The Toolblox Sparrow data folder |
| Diagnostic log | The Toolblox Sparrow data folder, with sessions, join tickets, and launch links removed |

Toolblox Sparrow has no sign-in, and never reads or stores Roblox sessions or account details. When
it opens Roblox, the Roblox app uses whichever account it already remembers.

The data folder is `%LOCALAPPDATA%\Toolblox Sparrow` on Windows and
`~/Library/Application Support/Toolblox Sparrow` on macOS. Uninstalling keeps it. To erase
everything, delete the folder. The two apps don't read each other's data.

### Diagnostic logs

Neither app uploads its diagnostic log. It leaves this device only if you copy or attach it
yourself, such as in a bug report.

### Network connections

The apps connect to these services directly. Each one receives your IP address and the details
of the request, under its own privacy policy.

- **Roblox, from Toolblox only** (`roblox.com`, `rbxcdn.com`, and their subdomains): to sign in through Roblox's own
  page, read account and game details, load avatars, check whether accounts and their friends are online, and
  join games. The [Roblox privacy policy](https://www.roblox.com/info/privacy) applies.
- **GitHub, from both apps** (`toolblox.dev`, `github.com`, and `githubusercontent.com`): to check for and
  download updates and the widget catalogue. Widget packages download from the address the
  catalogue lists for each one. GitHub's public release statistics count downloads of each file,
  including automatic updates, and show totals only. The
  [GitHub privacy statement](https://docs.github.com/site-policy/privacy-policies/github-general-privacy-statement)
  applies.

Toolblox Sparrow doesn't connect to Roblox's web services. It opens the Roblox app and, so several
can run at once, manages the lock on this device that limits Roblox to one client. The Roblox app
makes its own connections, whichever app opens it.

### This website

toolblox.dev is hosted on GitHub Pages, so GitHub receives your IP address and the pages you
request. The website sets no cookies. To show the latest version, the download and update
counts, and the number of GitHub stars, your browser asks the GitHub API for public repository
details. Downloads come from GitHub's release servers.

### Widgets

Widgets are made by third parties. An installed widget can read the data the app shows, which in
Toolblox includes account names and user IDs, and can connect to services its author chooses. No
widget can read Roblox sessions through either app. Catalogue review checks what each widget sends and where, but each widget's author
is responsible for how it handles data. Only install widgets you trust.

### Children

Neither app collects personal information from anyone, including children under 13.

### Changes and contact

Changes to this policy are published here, and its full history is public in the
[source code](https://github.com/BakedAleska/Toolblox/commits/main/site/src/legal/privacy.md). Ask
questions in a [GitHub issue](https://github.com/BakedAleska/Toolblox/issues).
