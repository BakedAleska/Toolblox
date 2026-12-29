/** What each edition's asset names add to its base name. `-Update.exe` is the installer again, so updates stay out of the download count of `-Setup.exe`. */
const SUFFIXES = ["-Setup.exe", "-Setup.exe.sig", "-Update.exe", ".dmg", ".app.tar.gz", ".app.tar.gz.sig"];

/**
 * Finds an edition's update files in a release, by update platform. `name` is the edition's asset base name, such as
 * `Toolblox-Sparrow`. Returns undefined when the release has none of the edition's assets, and fails when it has only
 * some of them, because an app refuses to open when its manifest has no entry for its platform.
 */
export function updateFiles(assets, name) {
  const found = SUFFIXES.map((suffix) => assets.find((asset) => asset.name === name + suffix));
  if (!found.some(Boolean)) return undefined;
  const missing = SUFFIXES.filter((_, index) => !found[index]).map((suffix) => name + suffix);
  if (missing.length) throw new Error(`The release is missing ${missing.join(", ")}.`);
  const [, installerSignature, installer, , archive, archiveSignature] = found;
  const macos = { file: archive, signature: archiveSignature };
  return {
    "windows-x86_64": { file: installer, signature: installerSignature },
    "darwin-aarch64": macos,
    "darwin-x86_64": macos,
  };
}
