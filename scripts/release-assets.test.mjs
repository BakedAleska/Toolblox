import { describe, expect, it } from "vitest";
import { updateFiles } from "./release-assets.mjs";

const assets = (name) =>
  ["-Setup.exe", "-Setup.exe.sig", "-Update.exe", ".dmg", ".app.tar.gz", ".app.tar.gz.sig"].map((suffix) => ({ name: name + suffix }));

describe("updateFiles", () => {
  it("keeps the editions of one release apart", () => {
    const release = [...assets("Toolblox-Sparrow"), ...assets("Toolblox")];
    for (const name of ["Toolblox", "Toolblox-Sparrow"]) {
      const files = updateFiles(release, name);
      expect(files["windows-x86_64"]).toEqual({ file: { name: `${name}-Update.exe` }, signature: { name: `${name}-Setup.exe.sig` } });
      for (const platform of ["darwin-aarch64", "darwin-x86_64"])
        expect(files[platform]).toEqual({ file: { name: `${name}.app.tar.gz` }, signature: { name: `${name}.app.tar.gz.sig` } });
    }
  });

  it("returns nothing for an edition the release doesn't have", () => {
    expect(updateFiles(assets("Toolblox"), "Toolblox-Sparrow")).toBeUndefined();
  });

  it("rejects a partial set of assets", () => {
    for (const { name } of assets("Toolblox-Sparrow")) {
      const partial = assets("Toolblox-Sparrow").filter((asset) => asset.name !== name);
      expect(() => updateFiles([...assets("Toolblox"), ...partial], "Toolblox-Sparrow")).toThrow(`missing ${name}.`);
    }
  });
});
