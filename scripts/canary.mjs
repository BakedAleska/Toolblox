/**
 * Builds the working tree as Toolblox Canary and installs it over the Toolblox on this PC:
 * `npm run canary`. A running Toolblox keeps running, and the new build opens on the next start.
 */
import { execSync } from "node:child_process";
import { copyFileSync, cpSync, existsSync, renameSync, rmSync } from "node:fs";
import { join } from "node:path";

if (process.platform !== "win32") {
  console.error("Installing Canary is supported only on Windows. Would `npm run tauri dev` work instead?");
  process.exit(1);
}

const install = join(process.env.LOCALAPPDATA, "Toolblox");
const app = join(install, "toolblox.exe");
if (!existsSync(app)) {
  console.error(`Toolblox isn't installed in ${install}. Can you run Toolblox-Setup.exe first?`);
  process.exit(1);
}

execSync("npm run tauri build -- --debug --no-bundle", { stdio: "inherit" });

/** Windows can't overwrite a running program, but can rename it. */
const previous = join(install, `toolblox.previous-${Date.now()}.exe`);
renameSync(app, previous);
try {
  copyFileSync("src-tauri/target/debug/toolblox.exe", app);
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
execSync('del /q "toolblox.previous-*.exe" 2>nul & exit /b 0', { cwd: install, stdio: "ignore" });
console.log("Canary installed. If Toolblox is open, quit it from the tray and open it again.");
