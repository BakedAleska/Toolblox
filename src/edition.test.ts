import { afterEach, describe, expect, it, vi } from "vitest";

/** Loads a module as the build for `mode`, in a browser window at `search`. */
const load = async <T,>(mode: string, search: string, path: string): Promise<T> => {
  vi.resetModules();
  vi.stubEnv("MODE", mode);
  vi.stubGlobal("window", { location: { search }, addEventListener: () => undefined });
  return import(path) as Promise<T>;
};
afterEach(() => { vi.unstubAllEnvs(); vi.unstubAllGlobals(); });

describe("edition", () => {
  it.each([["test", "toolblox", true], ["production", "toolblox", true], ["demo", "toolblox", true], ["canary", "canary", true], ["sparrow", "sparrow", false]])("mode %s builds %s", async (mode, id, accounts) => {
    const { edition } = await load<typeof import("./edition")>(mode, "", "./edition");
    expect(edition).toMatchObject({ id, accounts });
  });

  it.each(["", "?showcase"])("shows Sparrow without account data at '%s'", async (search) => {
    const { bridge } = await load<typeof import("./bridge")>("sparrow", search, "./bridge");
    const state = await bridge.getAppState();
    expect(state).toMatchObject({ edition: "sparrow", channel: "stable", accounts: [], recentPlaces: [], settings: { multiInstance: true, groups: [], tags: [], notes: [] } });
    expect(JSON.stringify([state.installedWidgets, state.catalogue])).not.toMatch(/accounts|roblox\.join/);
    const count = (await bridge.robloxClients()).length;
    await bridge.openRobloxClient();
    const clients = await bridge.robloxClients();
    expect(clients).toHaveLength(count + 1);
    await bridge.closeClient(clients[0].pid);
    expect(await bridge.closeAllClients()).toBe(count);
    expect(await bridge.robloxClients()).toEqual([]);
  });

  it.each([["sparrow", 0, 1], ["canary", 1, 0]])("in %s, a widget's join reaches the app or says why it can't", async (mode, joins, messages) => {
    const { createApi, syncWidgetHost } = await load<typeof import("./widgets/host")>(mode, "", "./widgets/host");
    const join = vi.fn(), notify = vi.fn();
    syncWidgetHost({} as never, { join, notify, navigate: () => undefined, refresh: async () => undefined });
    createApi({ id: "w", name: "W" } as never).join([1]);
    expect(join).toHaveBeenCalledTimes(joins);
    expect(notify).toHaveBeenCalledTimes(messages);
  });
});
