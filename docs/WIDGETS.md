# Widget development

A widget is a ZIP package with a `widget.json` manifest. Toolblox installs only packages listed in
its signed catalogue, and every catalogue widget passes marketplace review first. Development
builds also load unpacked widget folders from the `widgets` folder in the data folder.

## Editions

Toolblox and Toolblox Sparrow share one catalogue and one widget contract. Sparrow has no account
manager, so a widget must handle having no accounts:

- `getState().edition` is `"toolblox"` or `"sparrow"`, or `"canary"` in the development build.
  Versions before 0.5.5 don't have the field, and are always Toolblox.
- In Sparrow, `accounts` and `recentPlaces` are always empty, and so are `accounts.list` and
  `roblox.status`. `join` shows an error, and `roblox.join`, `widgetData.get`, and `widgetData.set`
  fail.
- Sparrow has no Accounts page, so contributions to the `accounts.*` slots don't render. The
  `dashboard.*` slots, and `replaceScreen("dashboard", …)`, apply to its **Home** page.
- `storage`, `share`, `log`, `network.fetch`, processes, pages, settings, and styles work the same.
- Each app has its own installed widgets and widget data.

Show an empty state rather than an error when `accounts` is empty: a new Toolblox install has none
either. Say in the widget's description when it needs accounts.

## Module widgets

A module widget declares `"module": "main.js"`. Toolblox imports that ES module into the app
window and calls its `activate` export with the host API. Module widgets have full access: they
can add pages, replace core screens, extend slots, restyle the app, and call every host method.
Roblox session cookies are the one exception. They never leave Rust, for widgets or for the
Toolblox interface itself.

```json
{
  "schemaVersion": 1,
  "id": "rogue_lineage",
  "name": "Rogue Lineage",
  "version": "1.0.0",
  "module": "main.js"
}
```

```js
export async function activate(toolblox) {
  const { React, ui } = toolblox;
  const h = React.createElement;

  toolblox.addToSlot("accounts.row", ({ account }) => h(ui.Badge, { variant: "outline" }, "Lightborn"));
  toolblox.registerPage(() => h(ui.Panel, { className: "p-4" }, "Widget page"));
  toolblox.registerSettings(() => h(ui.SwitchRow, { title: "Race icons", checked: true, change: () => {} }));
}

export function deactivate() {}
```

Use `toolblox.React` instead of bundling React. A second copy of React breaks hooks. JSX works
with any bundler configured to use `toolblox.React.createElement` as the JSX factory. Development
builds add the `examples/hello_world/` widget to the widgets folder once, as a starting point.

### Host API

| Member | Purpose |
| --- | --- |
| `widget` | This widget's `id`, `name`, and `version`. |
| `React`, `ui` | The app's React instance and components: `AccountCard`, `AccountName`, `Avatar`, `Badge`, `Button`, `Checkbox`, `ChoiceRow`, `DropdownMenu*`, `EmptyState`, `Group`, `IconButton`, `Input`, `Modal`, `Panel`, `PopoutButton`, `SectionTitle`, `SettingRow`, `SliderRow`, `Spinner`, `StatTile`, `Switch`, `SwitchRow`, `Tabs*`, `ToggleGroup*`, `FromWidget` (the one mark for anything from a widget, which Toolblox also puts on every slot contribution except `page.topbar`), `Tooltip*`, `cn`, and `system`, the control-surface style for system widgets: `Console`, `PowerButton`, `Split`, `Tiles`, `Tile`, `LabelButton`, `TileRow`, `Stepper`, `Segmented`, `Keycap`, `AddButton`, `RemoveButton`, `SelectButton`, and `usePopout`. |
| `getState()`, `useAppState()`, `onStateChange(listener)` | Current app state: accounts, settings, widgets, and recent places. |
| `navigate(route)`, `notify(message, kind)`, `refresh()`, `join(accountIds)` | App actions, including the Join flow. |
| `registerPage(Component)` | The widget's page at `/widgets/<id>`. |
| `registerSettings(Component)` | The widget's tab in Settings, named after the widget, at `/widgets/<id>/settings`. Toolblox's own tabs can't be replaced. |
| `replaceScreen(screen, Component)` | Replaces `"dashboard"`, `"accounts"`, or `"widgets"`. Settings can't be replaced. |
| `addToSlot(slot, Component, { order })` | Adds to a slot. See the table below. |
| `addStyles(css)` | Adds a stylesheet to the whole app, for example to override theme tokens on `:root`. |
| `storage.get()`, `storage.set(value)` | One JSON value for the widget, up to 1 MB. |
| `share.set(topic, value)`, `share.get(topic)`, `share.use(topic)`, `share.subscribe(listener)` | Values shared with other widgets by topic, in every Toolblox window. Added in 0.4.7. |
| `log.debug(message)`, `log.info`, `log.warn`, `log.error` | Writes to the Toolblox log under `widget:<id>`. |
| `request(method, params)` | Every IPC method below, with all permissions granted. |

Every registration returns a function that removes it. Toolblox also removes all of a widget's
contributions when it's disabled, updated, or uninstalled.

| Slot | Props | Placement |
| --- | --- | --- |
| `accounts.row` | `{ account }` | Under each account's name on the Accounts page. |
| `accounts.toolbar` | none | Start of the Accounts page toolbar. |
| `accounts.selection` | none | The Accounts selection bar, after **Join selected**. Added in 0.5.2. |
| `dashboard.stats` | none | Below the **Continue as** card on the Dashboard. Use `ui.StatTile`. |
| `dashboard.sections` | none | Below the Dashboard's online friends and issues. |
| `sidebar.footer` | `{ collapsed }` | Bottom of the sidebar. |
| `page.topbar` | none | The header of this widget's own page, in the main window and in its own window. Other widgets' entries don't appear there. |

Tailwind classes are compiled into the app ahead of time, so only classes the app already uses are
available. Ship other styles with `addStyles`.

### Own window

`ui.PopoutButton` is a topbar entry for `page.topbar`. It opens the widget's page in its own
window, and in that window it returns the page to the main window:

```js
toolblox.addToSlot("page.topbar", () => h(ui.PopoutButton));
```

A widget's module runs in one window at a time. Opening the widget in its own window unloads the
module from the main window and loads it in the new one, and closing that window brings it back,
so `activate` and `deactivate` run again each time. The new window shows the page, and a settings
button opens the settings component there. `navigate` does nothing in that window. Disabling,
updating, or uninstalling the widget closes its window. Processes keep running throughout.

### Failure handling

Each contribution renders inside an error boundary, so a failing widget shows an inline error
instead of breaking the screen. A widget that makes the app unusable can be bypassed by
starting Toolblox with `--safe-mode`. Safe
mode lasts for one session.

## Iframe widgets

Widgets can instead, or also, declare sandboxed pages: `"entry": "index.html"`,
`"settingsEntry": "settings.html"`, and `"dashboardEntry": "dashboard.html"`. These run with
`sandbox="allow-scripts"` and communicate with `postMessage`:

```js
window.parent.postMessage({
  type: "toolbloxRequest",
  request: { protocol: 1, requestId: crypto.randomUUID(), method: "accounts.list", params: {} },
}, "*");
```

Iframe surfaces receive only the permissions their manifest declares.

## IPC methods

Methods are listed in [`widget-ipc-v1.schema.json`](../schemas/widget-ipc-v1.schema.json).
`widgetData.get` and `widgetData.set` store per-account data namespaced by widget ID.
`network.fetch` accepts HTTPS text responses up to 1 MB. `process.spawn`, `process.send`,
`process.poll`, and `process.stop` run executables declared under `optional-bin/` with their
exact allowed arguments.

`log.write` takes `{ "message": string, "level"?: "debug" | "info" | "warn" | "error" }` and needs
no permission. Levels default to `info`.

## Logs

Toolblox writes one log for the app and its widgets: `logs/toolblox.log` in the data folder,
rotated at 1 MB with three older files kept. **Settings > About > Diagnostics** shows, copies, and opens
it. Widget records appear under `widget:<id>`, along with failed IPC requests, render and load
errors caught by the host, process starts and stops, and the first 200 lines of each process's
error output.

Release builds keep `info` and above; development builds also keep `debug`. Before a line is
written, Toolblox removes Roblox session cookies, join tickets, launch links, and the values of
keys such as `authorization`, `cookie`, `token`, and `password`. Messages over 8 KB are cut.
Redaction is a safety net, so widgets should still avoid logging secrets.

## Catalogue

The catalogue signs its exact JSON bytes with Ed25519. Each entry pins the package SHA-256 and
lists the widget's permissions. Changing whitespace after signing invalidates the signature.

### Publishing

Catalogue widgets live in `widgets/<id>/` in this repository, each with a `LICENSE` file. A
listing or update is one pull request that changes only that folder. `node scripts/widgets.mjs`
checks every folder, and after a merge the Pages workflow packages each one at
`https://toolblox.dev/catalogue/<id>/<version>/package.zip` and re-signs the catalogue.
Development builds without a catalogue URL list `widgets/` and `examples/` from the working tree
as their catalogue instead, so installs and updates can be tested before committing. Once a widget
from `widgets/` is installed, development builds reinstall it within a second of any file change,
stopping its processes first, and reload its module in every window.

Submitting a widget to the catalogue confirms that:

- you wrote it or have the right to distribute it, and its source is available under an
  [OSI-approved license](https://opensource.org/licenses) named in the submission;
- it follows the [Roblox Terms of Use](https://www.roblox.com/info/terms) and the rules of the
  game it supports;
- it doesn't use Roblox or Toolblox names, logos, or wording that suggests endorsement.

Review rejects widgets that:

- play, farm, or act in a game without the user;
- send input to the Roblox client that the user didn't turn on with a key or button, or without an
  indicator on screen while it runs. Conditions and scripts can pause or stop that input, but not
  start it;
- read or change Roblox client memory or files, or inject code into the client, including
  through `optional-bin/` executables. The exceptions are writing `ClientAppSettings.json` with
  flags on Roblox's allowlist, restoring the user's own file when turned off, and reading the logs
  Roblox writes for the server address and user ID of a join, as the Bootstrapper widget does. Changing a
  client's priority or efficiency mode doesn't touch its memory or files;
- send account names, user IDs, notes, or widget data anywhere the widget's description doesn't
  state;
- trade, sell, transfer, or share accounts, Robux, or items outside Roblox's own features;
- collect personal information from users, include advertising, or charge for access;
- hide what they do, such as through obfuscated code or downloaded scripts.

Listing a widget grants Toolblox the right to distribute the reviewed package. Toolblox can remove
a widget from the catalogue at any time, including when it breaks these rules, when Roblox
changes make it unsafe, or after a valid legal request. Report a widget, or request a copyright or
trademark takedown, in a [GitHub issue](https://github.com/BakedAleska/Toolblox/issues).
