<p align="center"><img src="public/assets/logo.svg" width="72" alt=""></p>

<h1 align="center">Toolblox</h1>

<p align="center">The source code for Toolblox Sparrow and Toolblox, free, open-source apps for playing Roblox.</p>

> [!IMPORTANT]
> **Looking to download an app?** Get it from **[toolblox.dev](https://toolblox.dev/#download)**.
> This repository is for development. The files on the releases page are used by the installers
> and updaters, and the "Source code" archives can't be run.

## Editions

One codebase builds separate apps. Each has its own name, icon, data, and updates, so they can be
installed side by side.

| | App | What it is |
| --- | --- | --- |
| <img src="public/assets/logo-sparrow.svg" width="32" alt=""> | **Toolblox Sparrow** | Runs several Roblox clients at once, and adds widgets for the games you play. No account manager, no sign-in. |
| <img src="public/assets/logo.svg" width="32" alt=""> | **Toolblox** | Everything in Sparrow, for players who also want to manage accounts. |

Both apps are free and open source, never inject code into Roblox, and keep their data on
this device. Sparrow is built without the account manager, so the sign-in code isn't in it.

## Development

Install Node.js 22, Rust, and the [Tauri prerequisites](https://tauri.app/start/prerequisites/),
then run:

```sh
npm install
npm run app
```

| Command | What it does |
| --- | --- |
| `npm run app` | Runs the full app as Toolblox Canary, its unreleased development build, with hot reload |
| `npm run app:sparrow` | Runs Toolblox Sparrow, with hot reload |
| `npm run canary` | Builds Toolblox Canary and installs it on this Windows PC |
| `npm run sparrow` | Builds Toolblox Sparrow and installs it on this Windows PC |
| `npm run demo` | Opens the app with sample data |
| `npm run dev` | Starts only the web interface, in a browser |

Don't use `npm run tauri dev` on its own: it runs as Toolblox, with the accounts and settings of the
installed copy and its widgets. Canary shares Toolblox's accounts, sessions, settings, and theme, but
keeps its own widgets. It never updates itself, so run `npm run canary` again after each change. Debug builds skip the update check. Set `TOOLBLOX_DATA_DIR` to keep a debug build's data
in another folder.

On macOS, run `scripts/dev-certificate.sh` once. It creates a local signing certificate that debug
builds are signed with, so Keychain's **Always Allow** and the Input Monitoring and Accessibility
permissions last across rebuilds instead of being asked for again after each one.

Before opening a pull request:

```sh
npm run check
npm test
cd src-tauri
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo clippy --all-targets --features sparrow -- -D warnings
cargo test
cargo test --features sparrow
```

## Project layout

| Path | Contents |
| --- | --- |
| `src` | The React interface |
| `src-tauri` | The Rust app: persistence, credentials, Roblox, updates, and widgets, and each edition's Tauri configuration and icons |
| `widgets` | The catalogue widgets, shared by both apps |
| `site` | [toolblox.dev](https://toolblox.dev): the download page, legal page, and developer docs |
| `scripts` | Release, update manifest, local install, logo, and license notice scripts |
| `docs` | Release process and the widget contract |

## Documentation

- [Developer docs](https://toolblox.dev/docs/) for the app and widgets
- [API docs](https://toolblox.dev/api/), generated from the Rust doc comments on every change
- [CONTRIBUTING.md](CONTRIBUTING.md) before opening an issue or pull request
- [docs/RELEASING.md](docs/RELEASING.md) for releases and [docs/WIDGETS.md](docs/WIDGETS.md) for
  the widget contract
- [PRODUCT.md](PRODUCT.md) for the product's commitments and scope

## Legal

The [privacy policy, security policy, license, and third-party notices](https://toolblox.dev/legal/) are
published on the website, from `site/src/legal` and `site/src/pages/legal.astro`. Report vulnerabilities privately, as described in [SECURITY.md](SECURITY.md).

Toolblox and Toolblox Sparrow aren't affiliated with or endorsed by Roblox Corporation. They're
available under the [MIT License](LICENSE), and each release includes `THIRD-PARTY-NOTICES.txt` with the licenses of
the software they're built from.

## Acknowledgements

macOS multiple instances build on research by two community projects. No code from either is
included.

- [multi-roblox-macos](https://github.com/Insadem/multi-roblox-macos) by Insadem identified
  the `/RobloxPlayerUniq` semaphore that Roblox uses as its single-instance lock on macOS.
- [rororo-mac](https://github.com/estevanhernandez-stack-ed/rororo-mac) (MIT License)
  confirmed the technique on current Roblox versions.
