# Product

<!-- impeccable:product-schema 1 -->

## Platform

adaptive

## Stack

- Tauri 2 provides the native Windows and macOS application shell.
- React, TypeScript, and Vite provide the interface and widget UI layer.
- Rust owns privileged native behavior, security-sensitive data, Roblox integration, process
  control, installation support, and the pre-UI update path.
- Windows releases use an NSIS installer. macOS releases use an application bundle and DMG.

## Editions

One codebase builds separate apps, chosen at build time. Each has its own name, icon, data, and
updates, and they can be installed side by side without affecting each other.

- **Toolblox Sparrow** is the minimal app, and the one the website leads with. It runs several
  Roblox clients at once and adds widgets. It has no account manager and no sign-in: that code
  isn't compiled into it.
- **Toolblox** is the full app: everything in Sparrow, for players who also want to manage
  accounts.
- **Toolblox Canary** is the development build of the full app. It isn't public, so user-facing
  copy never mentions it.

Account management is opt-in. Many players are wary of any app that asks them to sign in, so they
get it only by choosing Toolblox. Don't imply that the account manager is unsafe, and don't add
anything to Sparrow that needs a Roblox session. "Both apps" below means Toolblox and Sparrow.

## Users

Both apps are primarily for Windows-based Roblox players: Sparrow for those who run several
clients or want widgets, and Toolblox for those who also manage multiple accounts. macOS users are
a supported secondary audience. The project also serves outside contributors who build and share
game-specific widgets.

## Product Purpose

Sparrow lets players run several Roblox clients at once and add game-specific widgets. Toolblox
also lets them manage and launch multiple Roblox accounts safely from one local desktop app.
Success means growing both into a useful, trusted open-source community product.

## Positioning

Sparrow: "Run several Roblox clients at once, and add widgets for the games you play. No account
manager, no sign-in."

Toolblox combines local multi-account Roblox management with the same open widget system. Users can
add game-specific tools without giving a hosted service custody of their account sessions or
waiting for every feature to enter the core app.

## Core Commitments

Both apps repeat three commitments wherever users decide whether to trust them: the website hero
and highlights, the README, the dashboard, Settings, and Toolblox's sign-in flow. Use these titles
and keep each description to what the linked evidence shows for that app.

1. **Free and open source.** No ads or paid features. Every line of source code is public under
   the MIT License. Evidence: the repository and license.
2. **No injection.** Neither app injects code into Roblox, reads or changes its memory, or
   provides exploits, cheats, or any in-game advantage. Toolblox signs in through Roblox's own page
   and launches Roblox through its standard `roblox-player:` link, the same way the Roblox website
   does. Sparrow opens the Roblox app without a ticket, signed in as Roblox itself remembers. Evidence:
   `roblox.rs` (Toolblox only), `multi_instance.rs`, and `roblox_process.rs`. In both apps, on
   Windows, the multi-instance helper closes Roblox's single-instance handle so several clients can
   run at once. On macOS, the app removes the name of Roblox's single-instance semaphore. Don't
   describe either app as never touching the Roblox process.

   "No injection" means no exploits: no code in Roblox's process and no access to its memory.
   Keep it unconditional. Never qualify it with "unless", "except", or "only when", because
   players read any condition as "sometimes injects".
3. **Data stays on this device.** There's no server, account service, or telemetry in either app.
   - Toolblox stores accounts, notes, and settings on this device and sessions in the operating
     system's credential store. It connects only to Roblox and to GitHub for updates and widgets.
   - Sparrow stores settings, its theme, widget data, and logs on this device. It has no accounts
     or sessions to store, and connects only to GitHub for updates and widgets.

   Evidence: the [privacy policy](https://toolblox.dev/legal/#privacy), which lists every connection
   per app, and the source code. Installed widgets can connect to services their authors choose, so
   copy that covers widgets must say so.

Don't claim that either app is compliant with or approved under the Roblox Terms of Use. Say that
it shouldn't break any Roblox rules and is safe to use, and that Roblox decides how its terms are
enforced, so no outside app can promise how they'll be applied.

## Operating Context

Sparrow users open Roblox from the app or, on Windows, the Roblox website, run several clients at once, and
optionally run installed widgets. Toolblox users also sign into Roblox through Roblox's own login
page, keep several accounts organized, and launch Roblox with a chosen account. Contributors
develop the apps and widgets from source, while other users install packaged Windows or macOS
releases.

Every installed release starts through a native updater. The updater checks for a current,
cryptographically verified release and installs it before opening the main interface. Startup
fails closed when the version check can't be completed, so an outdated application can't run.

The project is primarily implemented and maintained with AI agents. A human briefly reviews
changes before they are merged or released.

## Capabilities and Constraints

Unless a line names one app, it applies to both.

- Users can run several Roblox clients at once and open another client. In Sparrow this is on by
  default and, on Windows, also covers clients started from the Roblox website while Sparrow is
  running. On macOS, only Sparrow can open the extra clients.
- Toolblox only: users can add, remove, annotate, sort, reorder, select, and launch Roblox
  accounts. Account data is stored locally, without a hosted account service.
- Toolblox only: Roblox session cookies must remain protected by operating-system-backed
  credential storage and must never leave the user's computer through Toolblox.
- Sparrow must not contain sign-in, session, or Roblox web request code.
- Toolblox and Sparrow never share data, settings, widgets, or updates. Canary uses Toolblox's
  accounts, sessions, settings, and theme, and keeps its own widgets and logs.
- Windows and macOS are supported, with Windows prioritized while both platforms remain
  functional.
- The main interface must not load until the native updater confirms the installed version is
  current or installs a cryptographically verified update.
- The update system must reject unsigned, invalid, older, or incompatible update artifacts.
- Installation and updates should use per-user scope where practical so routine operation
  doesn't require administrator access.
- Users can install, enable, disable, configure, update, and uninstall extensible widgets.
- Users can theme the app with custom CSS, which is also how themes are imported and exported.
  Setting a token in the CSS changes it across the app, and the color pickers in Settings show
  and edit those tokens for light and dark mode. A theme can't load anything from outside this
  device, and safe mode turns it off.
- Every color and radius in the interface comes from the tokens in `src/theme.css`, so a theme
  changes the whole app from one place.
- Module widgets run in the app window with full access to the interface and the host API. They
  can add screens, replace core screens other than Settings, extend any slot, and restyle the app.
  Both apps use the same catalogue. Widgets that need accounts work only in Toolblox.
  Safety comes from review: only widgets that pass marketplace review are listed in the signed
  catalogue, and unreviewed widgets load only in development builds.
- Roblox session cookies stay in Rust. No widget, and no part of the Toolblox interface, can
  read them.
- A widget that breaks the interface must be recoverable: safe mode starts the app without
  widgets, and every widget contribution renders inside an error boundary.
- Widget catalogue packages must be pinned and verified before extraction or execution.
- Source code is public under the MIT license and should remain practical for outside
  contributors to inspect and extend.
- A commercial code-signing certificate isn't currently viable. Release trust must come from
  cryptographic update signatures and transparent, reproducible evidence without claiming that
  the Windows executable itself is commercially signed.

## Planned Widget Capabilities

These aren't built yet. Each replaces the matching constraint above once it ships.

- Widget authors aren't limited to premade tools. Module widgets get the same reach as the app's
  own source, including opening their own windows, and the host API grows to match rather than
  wrapping them in narrow helpers.
- Release builds can install widgets that aren't in the catalogue. Installing one shows clear,
  repeated warnings that the widget is unreviewed and runs with full access, and the widget stays
  marked as unreviewed while installed.
- Users can turn an existing tool into a widget through a simple import, which generates a widget
  that wraps it. Scripts come first, then general applications. The wrapper starts, stops, and
  shows the tool from Toolblox. Wrapped tools follow the same catalogue review rules as
  other widgets when published.
- The Starlight docs at `toolblox.dev/docs/` serve committed widget authors, and cover the full
  host API, windows, processes, and packaging in depth.
- Catalogue widgets live in the `widgets/` folder of this repository. Listing or updating a
  widget is one pull request that changes only that widget's folder. Catalogue updates publish
  separately from app releases.

## Planned Theme Capabilities

These aren't built yet. They build on the token system, so it must stay the only source of colors
and radii.

- More globals can be set in Settings without writing CSS: accent color, corner radius, panel
  opacity, and backdrop blur. Each control sets one token, as font, text size, and density already
  do, and exported themes carry the values.
- Accent color derives the related tokens (`primary`, `ring`, `sidebar-primary`, and their
  foregrounds) so contrast stays readable.
- Users can keep several themes and switch between them, and start from bundled presets.
- Users can pick a background image for all pages or one page without writing CSS.

## Brand Commitments

The product names are Toolblox and Toolblox Sparrow, shortened to Sparrow once the full name has
been used nearby. Each app calls itself by its own name. The voice is plain, factual, concise, and
reassuring without making unsupported security claims. User-facing errors state what went wrong and
follow with a question that points toward a likely fix.

Every edition uses the same toolbox logo, recolored from one template in `scripts/logos.mjs`:

- Toolblox: body `#ffc107`, lid and handle `#455a64`, latches `#78909c`
- Toolblox Sparrow: body `#29b6f6`, lid and handle `#546e7a`, latches `#cfd8dc`
- Toolblox Canary: body `#546e7a`, lid and handle `#ffd600`, latches `#eceff1`

The interface should stay sleek and familiar while improving usability, maintainability, and
platform-native behavior.

Safety communication must make local data handling understandable to non-technical users. It
must distinguish what Toolblox can substantiate from what it can't guarantee.

## Evidence on Hand

- Toolblox stores sessions in Windows Credential Manager and the macOS login Keychain.
- Toolblox signs in through Roblox's own page rather than collecting a password.
- Sparrow is built without the sign-in, session, and Roblox web request modules, which the
  `sparrow` Cargo feature leaves out.
- Catalogue widgets are signed and hash-pinned, and are verified before installation.
- The source code and MIT license are public.
- Release VirusTotal results are planned once packaged releases are shipping. No results should
  be presented until they exist for the exact published artifacts.
- The project doesn't currently have a paid code-signing certificate or an Apple Developer ID.
  macOS builds are ad-hoc signed and not notarized. Future copy must not imply that releases are
  commercially signed or notarized unless this changes.
- No testimonials, independent security audit, or formal security certification are currently
  established and must not be fabricated.
- The only adoption metric is GitHub's public download count for `Toolblox-Setup.exe` on
  releases that also have `Toolblox-Update.exe`, plus `Toolblox.dmg`, `Toolblox-Sparrow-Setup.exe`,
  and `Toolblox-Sparrow.dmg`. It excludes automatic updates but can include repeat downloads and
  counts someone who downloads both apps twice, so copy must call it downloads, never users or
  installs.

## Product Principles

1. Keep user data local and minimize the sensitive data each app handles.
2. Account management is opt-in. Sparrow is complete without it, and players choose Toolblox when
   they want it.
3. Make safety claims specific, understandable, and supported by inspectable evidence.
4. Prevent outdated builds from reaching the main application and verify every update before
   installation.
5. Keep privileged operations in a narrow Rust host with explicit trust boundaries.
6. Keep the core small while enabling community-built, game-specific capabilities through
   reviewed widgets that can extend or reshape any part of the interface.
7. Design changes so AI agents can implement and maintain them reliably, with concise human
   review focused on product judgment and risk.

## Accessibility & Inclusion

Safety and privacy information should be understandable without security expertise. Important
status, warnings, and account states must not rely on color alone. The desktop interface should
remain usable across supported Windows and macOS display sizes, scaling settings, input methods,
and brightness modes.
