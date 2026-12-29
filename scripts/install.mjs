/**
 * Builds the working tree as one edition and installs it on this PC as its own app: `npm run canary` or
 * `npm run sparrow`. The first run uses the edition's installer. Later runs swap the program in the edition's own
 * folder, so a running copy keeps running and the new build opens on the next start. Toolblox itself is never changed.
 */
import { execFileSync, execSync } from "node:child_process";
import { copyFileSync, cpSync, existsSync, readFileSync, renameSync, rmSync } from "node:fs";
import { join } from "node:path";

const edition = process.argv[2];
const name = { canary: "Toolblox Canary", sparrow: "Toolblox Sparrow" }[edition];
if (!name) {
  console.error("Usage: node scripts/install.mjs <canary|sparrow>");
  process.exit(1);
}
if (process.platform !== "win32") {
  console.error(`Installing ${name} is supported only on Windows. Would \`npm run app${edition === "sparrow" ? ":sparrow" : ""}\` work instead?`);
  process.exit(1);
}

const program = `toolblox-${edition}`;
const install = join(process.env.LOCALAPPDATA, name);
const app = join(install, `${program}.exe`);
const installed = existsSync(app);

/** The preview overlay turns off updater artifacts, which need the signing key. */
const overlays = `--config src-tauri/tauri.${edition}.conf.json --config src-tauri/tauri.preview.conf.json`;
execSync(`npm run tauri build -- --debug ${installed ? "--no-bundle" : "--bundles nsis"} ${overlays}`, { stdio: "inherit" });

if (!installed) {
  const { version } = JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8"));
  execFileSync(`src-tauri/target/debug/bundle/nsis/${name}_${version}_x64-setup.exe`, ["/S"], { stdio: "inherit" });
  if (!existsSync(app)) throw new Error(`The installer finished, but ${app} is missing.`);
  console.log(`${name} installed in ${install}.`);
  process.exit();
}

/** Windows can't overwrite a running program, but can rename it. */
const previous = join(install, `${program}.previous-${Date.now()}.exe`);
renameSync(app, previous);
try {
  copyFileSync(`src-tauri/target/debug/${program}.exe`, app);
} catch (error) {
  rmSync(app, { force: true });
  renameSync(previous, app);
  throw error;
}
const helper = "resources/multi-instance";
try {
  cpSync(`src-tauri/${helper}`, join(install, helper), { recursive: true, filter: (path) => !path.endsWith(".ps1") });
} catch (error) {
  console.warn(`The multi-instance helper wasn't updated: ${error.message}`);
}
execSync(`del /q "${program}.previous-*.exe" 2>nul & exit /b 0`, { cwd: install, stdio: "ignore" });
console.log(`${name} updated. If it's open, quit it from the tray and open it again.`);
