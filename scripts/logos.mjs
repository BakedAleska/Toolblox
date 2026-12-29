/**
 * Draws every edition's logo from one template: `npm run logos`. To recolor an edition, change its palette and run
 * this again. It writes the interface and site logos, and the app icons of the editions that have an icon folder.
 * Toolblox's own icons in `src-tauri/icons/` are committed as they are and aren't regenerated.
 */
import { execSync } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const editions = [
  { palette: { body: "#ffc107", lid: "#455a64", latch: "#78909c" }, files: ["public/assets/logo.svg", "site/public/logo.svg"] },
  { palette: { body: "#29b6f6", lid: "#546e7a", latch: "#cfd8dc" }, files: ["public/assets/logo-sparrow.svg", "site/public/logo-sparrow.svg"], icons: "src-tauri/icons/sparrow" },
  { palette: { body: "#546e7a", lid: "#ffd600", latch: "#eceff1" }, files: ["public/assets/logo-canary.svg"], icons: "src-tauri/icons/canary" },
];
const ICONS = ["32x32.png", "128x128.png", "128x128@2x.png", "icon.icns", "icon.ico"];

const logo = ({ body, lid, latch }) => `<?xml version="1.0" encoding="utf-8"?><!-- Uploaded to: SVG Repo, www.svgrepo.com, Generator: SVG Repo Mixer Tools -->
<svg width="800px" height="800px" viewBox="0 0 14 14" role="img" focusable="false" aria-hidden="true" xmlns="http://www.w3.org/2000/svg"><path fill="${body}" d="M.99999991 6.14285713h12.00000018v5.42857151H.99999991z"/><path fill="${lid}" d="M13.00000009 6.14285713V4.71428568c0-.31542858-.256-.57142858-.57142858-.57142858H1.57142849c-.31542858 0-.57142858.256-.57142858.57142858v1.42857145h12.00000018zM5.57142855 4.1428571V2.99999994h2.57142861V4.1428571h.57142858V2.99999994c0-.31542858-.256-.57142858-.57142858-.57142858H5.57142855c-.31542858 0-.57142858.256-.57142858.57142858V4.1428571h.57142858z"/><path fill="${latch}" d="M2.71428565 5.57142855h1.71428574v2.57142861H2.71428565zm6.85714296 0h1.71428574v2.57142861H9.57142861z"/><path fill="${lid}" d="M2.71428565 7h1.71428574v.57142858H2.71428565zm6.85714296 0h1.71428574v.57142858H9.57142861z"/></svg>`;

for (const { palette, files, icons } of editions) {
  for (const file of files) writeFileSync(file, logo(palette));
  if (!icons) continue;
  const output = mkdtempSync(join(tmpdir(), "toolblox-icons-"));
  try {
    execSync(`npx tauri icon ${files[0]} -o "${output}"`, { stdio: "inherit" });
    mkdirSync(icons, { recursive: true });
    for (const icon of ICONS) copyFileSync(join(output, icon), join(icons, icon));
  } finally {
    rmSync(output, { recursive: true, force: true });
  }
}
