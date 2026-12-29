/**
 * Builds the signed update manifests and widget catalogue for GitHub Pages.
 *
 * Reads the latest GitHub release, takes the SHA-256 of each edition's Windows installer and macOS app archive from
 * `SHA256SUMS`, and writes `_site/` from the built site in `site/dist/` plus `updates/stable.json` for Toolblox,
 * `updates/sparrow.json` for Toolblox Sparrow when the release has it, and `catalogue/v1.json`, each with a detached
 * Ed25519 `.sig`.
 * The catalogue lists every widget in `widgets/`, packaged under `catalogue/<id>/<version>/`.
 * Private keys are base64 32-byte seeds in `MANIFEST_PRIVATE_KEY` and `CATALOGUE_PRIVATE_KEY`.
 */
import { createPrivateKey, sign } from "node:crypto";
import { cpSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { CHECKSUMS, parseChecksums } from "./checksums.mjs";
import { updateFiles } from "./release-assets.mjs";
import { packageWidgets } from "./widgets.mjs";

const MANIFEST_LIFETIME = 7 * 24 * 60 * 60;
const CLOCK_ALLOWANCE = 60 * 60;
/** Where `_site/catalogue/` is served. */
const CATALOGUE_URL = "https://toolblox.dev/catalogue/";

const repository = process.env.GITHUB_REPOSITORY || "BakedAleska/Toolblox";
const headers = { Accept: "application/vnd.github+json", ...(process.env.GITHUB_TOKEN && { Authorization: `Bearer ${process.env.GITHUB_TOKEN}` }) };

const privateKey = (name) => {
  const seed = Buffer.from(process.env[name] || "", "base64");
  if (seed.length !== 32) throw new Error(`${name} must be a base64 32-byte Ed25519 seed.`);
  return createPrivateKey({ key: Buffer.concat([Buffer.from("302e020100300506032b657004220420", "hex"), seed]), format: "der", type: "pkcs8" });
};

const download = async (url) => {
  const response = await fetch(url, { headers: { ...headers, Accept: "application/octet-stream" } });
  if (!response.ok) throw new Error(`Download failed with status ${response.status}: ${url}`);
  return Buffer.from(await response.arrayBuffer());
};

const writeSigned = (path, value, key) => {
  const bytes = Buffer.from(JSON.stringify(value, null, 2));
  writeFileSync(path, bytes);
  writeFileSync(`${path}.sig`, sign(null, bytes, key).toString("base64"));
};

const manifestKey = privateKey("MANIFEST_PRIVATE_KEY");
const catalogueKey = privateKey("CATALOGUE_PRIVATE_KEY");

const response = await fetch(`https://api.github.com/repos/${repository}/releases/latest`, { headers });
if (!response.ok) throw new Error(`The latest release couldn't be read (status ${response.status}).`);
const release = await response.json();
const version = release.tag_name.replace(/^v/, "");
if (!/^\d+\.\d+\.\d+(-[0-9A-Za-z.-]+)?$/.test(version)) throw new Error(`Release tag ${release.tag_name} isn't a semantic version.`);

const checksums = release.assets.find((entry) => entry.name === CHECKSUMS);
if (!checksums) throw new Error(`Release ${release.tag_name} has no ${CHECKSUMS} asset.`);
const sums = parseChecksums((await download(checksums.url)).toString("utf8"));

/** Returns the manifest's platform entries for an edition, or undefined when the release doesn't have the edition. */
const manifestPlatforms = async (name) => {
  const files = updateFiles(release.assets, name);
  if (!files) return undefined;
  const entries = Object.entries(files).map(async ([platform, { file, signature }]) => {
    const sha256 = sums.get(file.name);
    if (!sha256) throw new Error(`${CHECKSUMS} in release ${release.tag_name} has no ${file.name}.`);
    return [platform, { url: file.browser_download_url, sha256, signature: (await download(signature.url)).toString("utf8").trim() }];
  });
  return Object.fromEntries(await Promise.all(entries));
};
const stable = await manifestPlatforms("Toolblox");
if (!stable) throw new Error(`Release ${release.tag_name} has no Toolblox assets.`);
const manifests = { stable, sparrow: await manifestPlatforms("Toolblox-Sparrow") };
const now = Math.floor(Date.now() / 1000);
const publishedAt = now - CLOCK_ALLOWANCE;

rmSync("_site", { recursive: true, force: true });
cpSync("site/dist", "_site", { recursive: true });
cpSync("schemas", "_site/schemas", { recursive: true });
mkdirSync("_site/updates", { recursive: true });
mkdirSync("_site/catalogue", { recursive: true });
writeFileSync("_site/.nojekyll", "");

for (const [channel, platforms] of Object.entries(manifests)) {
  if (!platforms) {
    console.log(`Skipped the ${channel} manifest: release ${release.tag_name} doesn't have its assets.`);
    continue;
  }
  const expiresAt = publishedAt + MANIFEST_LIFETIME;
  writeSigned(`_site/updates/${channel}.json`, { schemaVersion: 1, channel, version, publishedAt, expiresAt, platforms }, manifestKey);
  console.log(`Published the ${channel} manifest for ${version} (${Object.keys(platforms).join(", ")}).`);
}
const entries = packageWidgets("widgets", "_site/catalogue", CATALOGUE_URL);
writeSigned("_site/catalogue/v1.json", { schemaVersion: 1, generatedAt: now, entries }, catalogueKey);

console.log(`Published ${entries.length} catalogue widgets.`);
