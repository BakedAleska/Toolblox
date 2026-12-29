/**
 * Prints release notes: `node scripts/release-notes.mjs <version> <SHA256SUMS file>`.
 *
 * Lists `feat`, `fix`, and `perf` commit subjects since the previous tag under a fixed download
 * section, so every release explains which file to download.
 */
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { parseChecksums } from "./checksums.mjs";

const [version, sumsFile] = process.argv.slice(2);
if (!version || !sumsFile) {
  console.error("Usage: node scripts/release-notes.mjs <version> <SHA256SUMS file>");
  process.exit(1);
}
const sums = parseChecksums(readFileSync(sumsFile, "utf8"));
const checksums = ["Toolblox-Sparrow-Setup.exe", "Toolblox-Sparrow.dmg", "Toolblox-Setup.exe", "Toolblox.dmg"].map((file) => {
  if (!sums.has(file)) throw new Error(`${sumsFile} has no ${file}.`);
  return `- SHA-256 of \`${file}\`: \`${sums.get(file)}\``;
});

const git = (...args) => execFileSync("git", args, { encoding: "utf8" }).trim();
let previous = "";
try { previous = git("describe", "--tags", "--abbrev=0", "--match", "v*", "HEAD^"); } catch { /* first release */ }
const subjects = git("log", "--format=%s", previous ? `${previous}..HEAD` : "HEAD").split("\n");

const sections = [["feat", "Features"], ["fix", "Fixes"], ["perf", "Performance"]].map(([type, title]) => {
  const items = subjects
    .map((subject) => subject.match(new RegExp(`^${type}(?:\\(([^)]+)\\))?!?: (.+)$`)))
    .filter(Boolean)
    .map(([, scope, text]) => `- ${text.charAt(0).toUpperCase()}${text.slice(1)}${scope ? ` (${scope})` : ""}`);
  return items.length ? `### ${title}\n\n${items.join("\n")}` : "";
}).filter(Boolean);

console.log(`## Download

### ⬇️ [Download from toolblox.dev](https://toolblox.dev/#download)

- **Toolblox Sparrow**: run several Roblox clients at once, and add widgets for the games you play. No account manager, no sign-in.
- **Toolblox**: the full app, for players who also want to manage accounts.

They're separate apps, so you can install either or both. For Windows 10 and 11, and macOS on Apple silicon and Intel. Installed copies update themselves the next time they open.

- **Windows**: if Windows shows "Windows protected your PC", select **More info**, then **Run anyway**. The apps aren't code-signed yet.
- **macOS**: the first time an app opens, macOS says it can't verify the developer. Select **Done**, then open **System Settings → Privacy & Security** and select **Open Anyway**. The apps aren't notarized yet.

> [!IMPORTANT]
> The files below are used by the installer and updater, so download the apps from [toolblox.dev](https://toolblox.dev/#download) instead. "Source code (zip)" and "Source code (tar.gz)" are added by GitHub automatically and don't contain the apps.

## Changes

${sections.join("\n\n") || "Maintenance and internal changes."}

## Checksums

${checksums.join("\n")}`);
