# Toolblox

Toolblox is a Windows-first, macOS-supported Tauri 2 desktop app for running several Roblox clients,
managing Roblox accounts, and installing reviewed game-specific widgets. `PRODUCT.md` is the product
authority.

## Editions

One codebase builds three separate apps: Toolblox (the full app), Toolblox Sparrow (multi Roblox and
widgets, no accounts), and Toolblox Canary (the full app's development build, not public).

- The Tauri overlay is the only switch: `src-tauri/tauri.sparrow.conf.json` or
  `tauri.canary.conf.json` sets the name, identifier, icons, Cargo feature, and Vite mode. No overlay
  builds Toolblox. Rust reads the edition from `edition.rs`, and the interface from `src/edition.ts`.
- Sparrow must not compile in account code: no `credentials`, `login`, `auto_rejoin`, or `roblox`
  modules, and no requests to Roblox's web services. Gate new account code out of the `sparrow`
  feature.
- Text that names the running app uses the edition name, never a literal "Toolblox".
- Canary shares Toolblox's accounts, sessions, settings, and theme (`edition::STORE`), so changes to
  their format must stay readable by the released Toolblox. Sparrow shares nothing.
- Never change Toolblox's identifier, data folder, update manifest, or asset names. Installed copies
  depend on them.
- Logos come from one template. Change `scripts/logos.mjs` and run `npm run logos`; don't edit the
  generated files.

## Stack and boundaries

- React, TypeScript, and Vite render the interface.
- Rust owns persistence, credentials, network calls, Roblox launch behavior, processes, updates,
  the system tray, autostart, and widget packaging.
- Secrets never cross into JavaScript. React receives account display data and opaque IDs only.
  This also applies to widgets, which run in the same JavaScript context as the interface.
- Module widgets (`src/widgets/host.tsx`) are full-trust: they receive the host API, the app's
  React components, and every IPC method. Don't add artificial limits to that API. Safety comes
  from catalogue review, signed and hash-pinned packages, safe mode, and error boundaries.
- Remote pages receive no Tauri capabilities. Legacy iframe widget surfaces stay sandboxed.
- Tests pin every place a session secret is read or exposed (`SECRET_ACCESS` in
  `credentials.rs`) and the permissions and CSP of the main webview and widget popouts
  (`lib.rs`). Changing either list needs security review. Widget IPC responses that contain a
  session cookie are blocked.
- Keep the implementation small. Prefer standard-library and native platform behavior over new
  dependencies or speculative abstractions.

## Code style

- Use plain, factual doc comments for non-obvious behavior. Avoid explanatory inline comments.
- Repeat the three core commitments in `PRODUCT.md` (free and open source, no injection, data
  stays on this device) with their exact titles. Never claim Roblox Terms of Use compliance, and
  don't add a feature that would make a commitment untrue.
- Keep user-facing text short, neutral, and professional. Use sentence case, short noun or verb
  phrases for labels, and one factual sentence for descriptions. Avoid conversational filler and
  second-person asides. Use one term per concept, such as "In game", "permissions", and "this
  device". Use contractions consistently.
- Error messages state what failed, followed by a question that points toward recovery.
- Validate every trust boundary and redact cookies, tickets, authorization headers, and launch
  URLs from logs and errors.
- Preserve Windows and macOS behavior together. Platform-specific code must have a sibling path
  or an explicit unsupported state.

## UI

- Keep the information architecture stable, with a minimal, neutral visual language.
- Build UI from Tailwind CSS and the shadcn/ui components in `src/components/ui` (Base UI,
  `base-nova` style). Add components with `npx shadcn@latest add <name>`. Theme tokens live in
  `src/index.css`. Don't add libraries that inject `<style>` tags at runtime; the CSP blocks them.
- Design for the default 900×500 window first. Larger windows get more columns, not more
  whitespace: `Screen` is a container capped at `max-w-[120rem]`, and pages switch layout with
  `@5xl:` and wider container queries. The sidebar is user-resizable and snaps to icon-only when
  dragged narrow. Sparrow has its own layout, described below.
- Toolblox Sparrow's interface is in `src/sparrow/`, chosen by `hasAccounts`. It's lighter than
  Toolblox: an icon-only sidebar of fixed width, a status bar for anything true on every page, and a
  slim title row. Its own pages use the shared `column` width (Home is wider, with two columns) and group with space and dividers, not
  `Panel`. Give each page one primary action, state each fact once, and describe a row only when its
  label would mislead. `brand` marks multi Roblox as on and the open clients, and nothing else.
- Menus opened from a field sit flush with that field: pass the field as `anchor` to
  `DropdownMenuContent`, align to its start, match its width (`className="min-w-0"`), and pass
  `arrow={false}`. Other menus keep the arrow that points at their trigger.
- Style only through the tokens in `src/theme.css`. Never hardcode a color, radius, or shadow
  color, in class names or inline styles. A custom theme overrides these tokens, and
  `src/globals.test.ts` enforces this. Add a token when a new value is needed.
- Keep the palette neutral. Don't use purple accents. Status colors are `success`, `warning`,
  and `destructive`, and status is never conveyed by color alone.
- Use semantic HTML, visible keyboard focus, labelled controls, reduced-motion support, and
  responsive layouts.
- Avoid popups. A form, list, editor, picker, or anything with more than a sentence and one
  choice is a page: a route with a `Screen`, a back button in `actions`, and its primary action
  in `tools`, laid out with `Panel` and `Group` like every other page. Hand the page its subject
  through a module-level setter (as `editGroup` and `searchDestinationFor` do), and return to the
  previous page when it opens without one.
- A popup is only for an extremely simple step: confirming or cancelling an action in one
  sentence, such as a delete. These use `Modal` with the `landscape` shape: a wide, short
  rectangle with a divided title row, then the description with Cancel and the action beside it, not
  on their own row, and the height set by the text. Don't give a confirmation a fixed height. `portrait` remains
  only for widgets that already use it. Don't add other sizes.
- Use the shared spacing scale: 4, 8, 12, 16, and 24 pixels.
- Radii: 6 pixels for controls (`rounded-lg`), 9 for panels (`rounded-xl`), 12 for the hero
  (`rounded-2xl`). Surfaces use tonal layering and hairline rings; only floating layers (menus,
  dialogs, toasts) get shadows. Group related rows in one `Panel` with dividers.
- Catalogue widgets live only in `widgets/<id>/`, each with its own `LICENSE`. App code never
  imports from `widgets/`. App tests cover the host contract, not specific widgets.
- A widget pull request changes only its own `widgets/<id>/` folder. Only the workflow that runs
  on `main` after merge can use the catalogue signing key.

## Changelogs

- Each version has `changelogs/<version>.md`, such as `changelogs/0.4.0-beta.md`. Every
  user-facing change adds a line to the unreleased version's file, marked `*Unreleased*` until the
  release sets the date.
- Write for players, in plain language, with enough detail to find and use each change. The
  app shows each file on its changelog page: use headings, bold, and bullets only, no tables or
  HTML.
- A line with only `---` starts a new section. Separate new features, changes, and fixes this
  way.
- Describe what changed for the user, not the code. Leave out refactors, tests, and CI.

## Verification

- Frontend changes run `npm run check` and relevant tests.
- Rust changes run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and
  `cargo test` from `src-tauri`. Run Clippy and the tests again with `--features sparrow`.
- Security-sensitive branches, parsers, persistence, migration, updater decisions, widget
  packaging, and safe mode require focused tests.
- On the maintainer's Windows PC, Toolblox, Sparrow, and Canary are installed side by side as
  separate apps. After finishing changes to `src`, `src-tauri`, or `public`, run `npm run canary`,
  and also `npm run sparrow` when they affect Sparrow. Never install over the released Toolblox.
- Don't claim a workflow works from a build alone. Verify it in the running app.
