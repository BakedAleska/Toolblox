# Releasing Toolblox

One release carries both public apps, Toolblox and Toolblox Sparrow, with the same version. Toolblox
Canary is never released.

## Publish a release

1. Check that `changelogs/<version>.md` on `main` is marked `*Unreleased*` and describes what's
   on `main`. The workflow stops if the file is missing or already dated.
2. Open **Actions → Release → Run workflow** on `main`.
3. Enter the new version without the leading `v`, such as `0.3.0-beta`. It must be newer than
   the current one.
4. Run it. Tick **Build only** first to test a build without publishing anything.

There's no need to wait for CI first. The workflow builds while CI runs, and publishes only if CI
passes on the same commit. CI doesn't run on the commit a release makes, so to release again
straight after one, run **Actions → CI** on `main`. Don't push to `main` while a release runs, or
its version commit can't be pushed.

The workflow sets the version in every file, replaces `*Unreleased*` in the changelog with the
date, builds and signs both apps' Windows installers on Windows and universal macOS apps on macOS in
parallel, commits `chore(release): <version>`, tags `v<version>`, and publishes a GitHub release with
each app's installer and disk image, their updater files, notes generated from `feat`, `fix`, and
`perf` commits, and the SHA-256 digest of every download. It then deploys the update manifests, so
installed apps update the next time they open.

Use Conventional Commits so the notes stay accurate. `scripts/set-version.mjs` and
`scripts/release-notes.mjs` can also run locally.

### The first Sparrow release

Sparrow's release builds can't open until `updates/sparrow.json` is published, which happens in the
Pages deploy at the end of the release. Check that the deploy finished and that
`https://toolblox.dev/updates/sparrow.json` answers before announcing the release. If the deploy
failed, run **Actions → Pages → Run workflow**.

Releases from before Sparrow have no Sparrow files. The Pages workflow leaves out
`updates/sparrow.json` while the latest release is one of them.

## Update manifests

Release builds are fail-closed. On every launch they download their app's signed update manifest and
refuse to open if it's missing, invalid, expired, or for another channel. Toolblox reads
`stable.json` on the `stable` channel, and Sparrow reads `sparrow.json` on the `sparrow` channel.
Debug builds skip this check, and Canary never updates.

The Pages workflow (`.github/workflows/pages.yml`) re-signs both manifests daily, after every
release, and on demand. Each manifest is valid for seven days. The workflow re-enables itself on
every run, because GitHub disables scheduled workflows after 60 days without repository activity.
GitHub notifies the account that last changed the schedule when a scheduled run fails.

If a manifest ever expires, run **Actions → Pages → Run workflow**. Installed apps open again
on their next launch.

## Pages deployments

`pages.yml` is the only workflow that deploys GitHub Pages. The Release and Docs workflows call
it instead of deploying themselves, and only `main` may deploy to the `github-pages` environment.
Deploys run one at a time. After each one, every deployment except the newest successful one is
deleted, so the repository keeps a single deployment.

The site contains the Astro project in `site/` (the download page, and the widget docs built with
Starlight under `/docs/`), the update manifests and widget catalogue, and the API docs under
`/api/`. The Docs workflow regenerates the API docs with rustdoc whenever Rust
code changes and replaces the `docs` branch with a single commit of the output.

## Domain

`toolblox.dev` is registered with Cloudflare. A Cloudflare Worker named `toolblox-site`, routed
to `toolblox.dev/*`, serves the Pages site at that domain:

```js
export default {
  fetch(request) {
    const { pathname, search } = new URL(request.url);
    return fetch(`https://bakedaleska.github.io/Toolblox${pathname}${search}`);
  },
};
```

The app's HTTP client doesn't follow redirects, and builds up to 0.2.0 beta fetch from
`bakedaleska.github.io`. Don't add a `CNAME` to Pages or a Cloudflare redirect rule: either one
answers one set of builds with a redirect, and those apps stop opening once their manifest
expires. Builds made after 0.2.0 beta, and every Sparrow build, fetch from `toolblox.dev`. Once no supported build uses
`github.io`, Pages can take the custom domain directly and the Worker can be removed.

## Endpoints and keys

| Value | Where it lives |
| --- | --- |
| Toolblox update manifest | `https://toolblox.dev/updates/stable.json` and `.sig` |
| Sparrow update manifest | `https://toolblox.dev/updates/sparrow.json` and `.sig` |
| Widget catalogue, shared by both apps | `https://toolblox.dev/catalogue/v1.json` and `.sig` |
| Manifest public key | `EuDCNgMRTr2hMG4/aNBJH2gFK/i6VAkQRlc1YFSlh1U=` |
| Catalogue public key | `SRsx1ZzYpQGnV6NhPa00Mt5I6xubH3DXuNdGOfbQSVE=` |
| Updater public key | `plugins.updater.pubkey` in `src-tauri/tauri.conf.json` |

The private keys are the `MANIFEST_PRIVATE_KEY`, `CATALOGUE_PRIVATE_KEY`,
`TAURI_SIGNING_PRIVATE_KEY`, and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` repository secrets. GitHub
secrets can't be read back, so keep an offline copy. Losing or leaking a key means shipping a
build with a new public key, which existing installs can't update to automatically.

## Assets

Every release has one download per app and platform:

| File | Toolblox | Toolblox Sparrow |
| --- | --- | --- |
| Windows download | `Toolblox-Setup.exe` | `Toolblox-Sparrow-Setup.exe` |
| Windows update signature | `Toolblox-Setup.exe.sig` | `Toolblox-Sparrow-Setup.exe.sig` |
| Windows update, the same bytes as the download | `Toolblox-Update.exe` | `Toolblox-Sparrow-Update.exe` |
| macOS download | `Toolblox.dmg` | `Toolblox-Sparrow.dmg` |
| macOS update, the universal app | `Toolblox.app.tar.gz` | `Toolblox-Sparrow.app.tar.gz` |
| macOS update signature | `Toolblox.app.tar.gz.sig` | `Toolblox-Sparrow.app.tar.gz.sig` |

Each manifest lists its app's macOS update as both `darwin-aarch64` and `darwin-x86_64`. `SHA256SUMS`
lists the SHA-256 of every download and update, so manifest builds don't download them. Releases also
include one `THIRD-PARTY-NOTICES.txt` for both apps, which `scripts/third-party-notices.mjs`
generates from the Rust crates and npm packages in the build. Settings links to the notices of the
installed version. The download page links to `releases/latest/download/<file>`, and installed apps
update from these files, so the names must not change. Don't attach ZIP files; people extract them
and try to run the app without installing it.

macOS builds are ad-hoc signed (`tauri.macos.conf.json`) and not notarized. Release builds refuse to
open without a manifest entry for their platform, so every release must include both platforms for
both apps. The Pages workflow fails when the latest release has only some of an app's files.

## Usage

Neither app has telemetry. Updates download the `-Update.exe` and `.app.tar.gz` files, so the
`-Setup.exe` and `.dmg` counts are manual downloads only, re-downloads included. Someone who
downloads both apps counts twice. Manifest builds read hashes from `SHA256SUMS`, so for releases that have it the update
counts are exact. Older releases were also downloaded once per Pages deploy, counted by the
matching `.sig` downloads. Releases without `Toolblox-Update.exe` mix updates and downloads, and the
download page leaves them out. List the counts with:

```sh
gh api repos/BakedAleska/Toolblox/releases --jq '.[] | "\(.tag_name) \([.assets[] | "\(.name)=\(.download_count)"] | join(" "))"'
```
