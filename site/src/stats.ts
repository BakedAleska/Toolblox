/** A GitHub release, reduced to the fields the website reads. */
export interface Release {
  tag_name: string;
  html_url: string;
  published_at: string;
  draft: boolean;
  prerelease: boolean;
  assets: { name: string; download_count: number }[];
}

/** Counts for each platform. */
export interface Totals {
  windows: number;
  macos: number;
}

/** GitHub endpoint listing every release, newest first. */
export const RELEASES_URL = "https://api.github.com/repos/BakedAleska/Toolblox/releases?per_page=100";

/** The name each public app's release files start with. */
export const APP_FILES = { sparrow: "Toolblox-Sparrow", toolblox: "Toolblox" } as const;

/** One public app. */
export type App = keyof typeof APP_FILES;

/** The release that `releases/latest/download` links point to. */
export const latestRelease = (releases: Release[]) => releases.find((release) => !release.draft && !release.prerelease);

/** Sums both platforms. */
export const sum = ({ windows, macos }: Totals) => windows + macos;

/**
 * Sums one app's installer downloads per platform. Re-downloads count again. Windows installers
 * count only from releases with a separate `-Update.exe`, because before 0.3.0 the updater also
 * downloaded the installer.
 */
export function countDownloads(releases: Release[], app: App): Totals {
  const file = APP_FILES[app];
  const totals = { windows: 0, macos: 0 };
  for (const release of releases) {
    const separateUpdater = release.assets.some((asset) => asset.name === `${file}-Update.exe`);
    for (const asset of release.assets) {
      if (asset.name === `${file}.dmg`) totals.macos += asset.download_count;
      if (asset.name === `${file}-Setup.exe` && separateUpdater) totals.windows += asset.download_count;
    }
  }
  return totals;
}

/**
 * Sums one app's updates per platform: downloads of its `-Update.exe` and `.app.tar.gz`.
 * Releases without `SHA256SUMS` were also downloaded once per manifest build, so those builds,
 * counted by downloads of the matching `.sig`, are subtracted.
 */
export function countUpdates(releases: Release[], app: App): Totals {
  const file = APP_FILES[app];
  const totals = { windows: 0, macos: 0 };
  for (const release of releases) {
    const count = (name: string) => release.assets.find((asset) => asset.name === name)?.download_count ?? 0;
    const builds = (signature: string) => (release.assets.some((asset) => asset.name === "SHA256SUMS") ? 0 : count(signature));
    totals.windows += Math.max(0, count(`${file}-Update.exe`) - builds(`${file}-Setup.exe.sig`));
    totals.macos += Math.max(0, count(`${file}.app.tar.gz`) - builds(`${file}.app.tar.gz.sig`));
  }
  return totals;
}

/** Formats a release tag for display, such as `0.3.1 beta` for `v0.3.1-beta`. */
export const formatVersion = (tag: string) => tag.replace(/^v/, "").replace("-", " ");

/** Formats a count with thousands separators. */
export const formatCount = (count: number) => count.toLocaleString("en-US");
