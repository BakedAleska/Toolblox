import { describe, expect, it } from "vitest";
import { accountName, accountsForGame, noteEntry, inGame, isNote, listEntries, SIDEBAR_COLLAPSED, SIDEBAR_MAX, SIDEBAR_MIN, clampSidebarWidth, currentGame, failureReport, noteFor, setTagMember, settingsLoaded, settingsSaveEnded, shownSettings, tagMembers, filterLog, opaqueSquare, logWidgets, matchAccount, newestFirst, parseJoinTarget, parsePlaceId, relativeTime, targetUserId, sortAccounts, stepSidebarWidth } from "./logic";
import type { SettingsSync } from "./logic";
import type { Account, AccountTag, Settings } from "./types";

const account = (id: number, name: string, addedAt: number, lastPlayedAt?: number): Account => ({
  id,
  name,
  displayName: name,
  notes: "",
  addedAt,
  lastPlayedAt,
  presence: "offline",
});

describe("relativeTime", () => {
  it("accepts Unix seconds and JavaScript milliseconds", () => {
    const now = 1_800_000_000_000;
    expect(relativeTime(1_799_999_880, now)).toBe("Last played 2m ago");
    expect(relativeTime(1_799_999_880_000, now)).toBe("Last played 2m ago");
  });
});

describe("sortAccounts", () => {
  it("keeps manual order and sorts the other supported modes", () => {
    const accounts = [account(1, "Zulu", 1), account(2, "Alpha", 2, 3)];
    expect(sortAccounts(accounts, "manual").map(({ id }) => id)).toEqual([1, 2]);
    expect(sortAccounts(accounts, "alphabetical").map(({ id }) => id)).toEqual([2, 1]);
    expect(sortAccounts(accounts, "last_played").map(({ id }) => id)).toEqual([2, 1]);
  });
});

describe("matchAccount", () => {
  const farmer = { ...account(1, "builderman_alt", 0), displayName: "Builder", notes: "Main farming account" };
  it("matches every word across names and notes in any order", () => {
    expect(matchAccount(farmer, "builder")).toBe("name");
    expect(matchAccount(farmer, "ALT build")).toBe("name");
    expect(matchAccount(farmer, "farm main")).toBe("notes");
    expect(matchAccount(farmer, "builder farming")).toBe("notes");
    expect(matchAccount(farmer, "  ")).toBe("name");
  });
  it("matches tag names passed as extra text", () => {
    expect(matchAccount(farmer, "trading builder", "Trading Main")).toBe("notes");
    expect(matchAccount(farmer, "trading")).toBe(false);
  });
  it("rejects a query with any missing word", () => {
    expect(matchAccount(farmer, "builder trading")).toBe(false);
  });
});

describe("parseJoinTarget", () => {
  it("reads players from @ and a user ID or a profile link", () => {
    expect(parseJoinTarget(" @156 ")).toBe("@156");
    expect(parseJoinTarget("https://www.roblox.com/users/156/profile")).toBe("@156");
    expect(parseJoinTarget("roblox.com/users/156")).toBe("@156");
    expect(targetUserId("@156")).toBe(156);
    expect(targetUserId("1818")).toBeUndefined();
  });
  it("keeps place parsing and rejects usernames and invalid IDs", () => {
    expect(parseJoinTarget("1818")).toBe("1818");
    expect(parseJoinTarget("https://www.roblox.com/games/1818/x")).toBe("1818");
    for (const input of ["@builderman", "@", "@0", "@1 2", "https://www.roblox.com/users/x/profile", "https://example.com/users/156"]) expect(parseJoinTarget(input)).toBeUndefined();
  });
});

describe("parsePlaceId", () => {
  it("accepts numeric IDs and Roblox game URLs only", () => {
    expect(parsePlaceId("1818")).toBe("1818");
    expect(parsePlaceId("https://www.roblox.com/games/1818/Classic-Crossroads")).toBe("1818");
    expect(parsePlaceId("words 1818")).toBeUndefined();
    expect(parsePlaceId("https://example.com/games/1818")).toBeUndefined();
    expect(parsePlaceId("https://roblox.com/users/1818")).toBeUndefined();
    expect(parsePlaceId("roblox.com/games/1818/Classic-Crossroads")).toBe("1818");
    expect(parsePlaceId("http://web.roblox.com/games/1818")).toBe("1818");
    expect(parsePlaceId("https://www.roblox.com/games/start?placeId=1818")).toBe("1818");
    expect(parsePlaceId("https://roblox.com.example.com/games/1818")).toBeUndefined();
    expect(parsePlaceId("https://evilroblox.com/games/1818")).toBeUndefined();
    expect(parsePlaceId("javascript:alert(1818)")).toBeUndefined();
  });
});

describe("sidebar width", () => {
  it("snaps narrow drags to icon-only and clamps wide ones", () => {
    expect(clampSidebarWidth(80)).toBe(SIDEBAR_COLLAPSED);
    expect(clampSidebarWidth(130)).toBe(SIDEBAR_MIN);
    expect(clampSidebarWidth(250.4)).toBe(250);
    expect(clampSidebarWidth(900)).toBe(SIDEBAR_MAX);
  });

  it("steps across the collapsed threshold with the keyboard", () => {
    expect(stepSidebarWidth(SIDEBAR_COLLAPSED, true)).toBe(SIDEBAR_MIN);
    expect(stepSidebarWidth(SIDEBAR_MIN, false)).toBe(SIDEBAR_COLLAPSED);
    expect(stepSidebarWidth(SIDEBAR_MAX, true)).toBe(SIDEBAR_MAX);
    expect(stepSidebarWidth(200, true)).toBe(216);
  });
});

describe("newestFirst", () => {
  it("reverses records and keeps continuation lines under their record", () => {
    expect(newestFirst("a\nb\n  b2\n  b3\nc")).toBe("c\nb\n  b2\n  b3\na");
    expect(newestFirst("")).toBe("");
  });
});

describe("filterLog", () => {
  const log = [
    "2026-09-24T18:02:11.412Z INFO  toolblox: starting",
    "2026-09-24T18:02:12.000Z INFO  widget:rogue_lineage: Mana bar found",
    "  continued",
    "2026-09-24T18:02:13.000Z WARN  interface: Text with widget:rogue_lineage: inside",
    "2026-09-24T18:02:14.000Z WARN  widget:trade_tracker: Request failed",
  ].join("\n");

  it("keeps one widget's records with their continuation lines", () => {
    expect(filterLog(log, "rogue_lineage")).toBe("2026-09-24T18:02:12.000Z INFO  widget:rogue_lineage: Mana bar found\n  continued");
  });

  it("keeps Toolblox's own records, including messages that mention a widget", () => {
    expect(filterLog(log, "app").split("\n")).toEqual([
      "2026-09-24T18:02:11.412Z INFO  toolblox: starting",
      "2026-09-24T18:02:13.000Z WARN  interface: Text with widget:rogue_lineage: inside",
    ]);
  });

  it("keeps everything for all sources and nothing for an unknown one", () => {
    expect(filterLog(log, "all")).toBe(log);
    expect(filterLog(log, "missing")).toBe("");
    expect(filterLog("", "app")).toBe("");
  });

  it("lists the widgets that wrote to the log", () => {
    expect(logWidgets(log)).toEqual(["rogue_lineage", "trade_tracker"]);
  });
});

describe("failureReport", () => {
  it("puts the version, platform, and error above the recent log", () => {
    expect(failureReport("Join failed. Is Roblox installed?", "0.4.8-beta", "macOS", "line one\nline two\n")).toBe(
      "Toolblox 0.4.8-beta on macOS\nError: Join failed. Is Roblox installed?\n\nRecent log:\nline one\nline two");
    expect(failureReport("Oops.", "1.0.0", "Windows", "  ")).toMatch(/Recent log:\nThe log is empty\.$/);
  });
});

describe("opaqueSquare", () => {
  const pixels = (width: number, height: number, opaque: [number, number][]) => {
    const data = new Uint8ClampedArray(width * height * 4);
    for (const [x, y] of opaque) data[(y * width + x) * 4 + 3] = 255;
    return data;
  };

  it("fits a square around the visible pixels, centred on them", () => {
    expect(opaqueSquare(pixels(10, 10, [[4, 2], [5, 7]]), 10, 10)).toEqual([2, 2, 6]);
    expect(opaqueSquare(pixels(4, 4, [[0, 0], [3, 3]]), 4, 4)).toEqual([0, 0, 4]);
  });

  it("returns nothing for a fully transparent image", () => {
    expect(opaqueSquare(pixels(4, 4, []), 4, 4)).toBeUndefined();
  });
});

describe("game notes and tags", () => {
  it("uses the default destination's game, but not a followed player", () => {
    expect(currentGame("2753915549")).toBe("2753915549");
    expect(currentGame("@156")).toBeUndefined();
    expect(currentGame("")).toBeUndefined();
  });
  it("reads the game's note, or the general note without a game", () => {
    const farmer = { ...account(1, "farmer", 0), notes: "General", gameNotes: { "1": "Raids" } };
    expect(noteFor(farmer)).toBe("General");
    expect(noteFor(farmer, "1")).toBe("Raids");
    expect(noteFor(farmer, "2")).toBe("");
  });
  it("keeps tag members separate for each game", () => {
    let tag: AccountTag = { id: "t", name: "Main", color: "green", accountIds: [1] };
    tag = setTagMember(tag, 2, true, "9");
    expect(tagMembers(tag)).toEqual([1]);
    expect(tagMembers(tag, "9")).toEqual([2]);
    expect(tagMembers(setTagMember(tag, 2, true, "9"), "9")).toEqual([2]);
    expect(tagMembers(setTagMember(tag, 1, false), "9")).toEqual([2]);
    expect(tagMembers(setTagMember(tag, 1, false))).toEqual([]);
  });
});

describe("per-game accounts page", () => {
  const note = (id: number, text: string, game?: string) => ({ id, text, game, pinned: true, tagIds: [], addedAt: 5 });
  const settings = (placeId: string) => ({ placeId, accountOrders: { "1": [-1, 2], "": [2, 1] }, notes: [note(-1, "Restock\nBuy potions", "1"), note(-2, "General")] }) as unknown as Settings;
  const accounts = [{ ...account(1, "a", 0), pinned: true, placeId: "7", pinnedGames: ["2"], gamePlaces: { "1": "8" } }, { ...account(2, "b", 0), pinnedGames: ["1"] }];

  it("uses the current game's pins, destinations, and order", () => {
    expect(accountsForGame(accounts, settings("1")).map(({ id, pinned, placeId }) => [id, pinned, placeId])).toEqual([[2, true, undefined], [1, false, "8"]]);
    expect(accountsForGame(accounts, settings("2")).map(({ id, pinned, placeId }) => [id, pinned, placeId])).toEqual([[1, true, undefined], [2, false, undefined]]);
  });
  it("uses the general values without a game", () => {
    for (const placeId of ["", "@156"]) expect(accountsForGame(accounts, settings(placeId)).map(({ id, pinned, placeId }) => [id, pinned, placeId])).toEqual([[2, undefined, undefined], [1, true, "7"]]);
  });
  it("lists only the current game's notes, in its order, named by their first line", () => {
    const entries = listEntries(accountsForGame(accounts, settings("1")), settings("1"));
    expect(entries.map(({ id }) => id)).toEqual([-1, 2, 1]);
    expect(entries.filter(isNote)[0]).toMatchObject({ name: "Restock", notes: "Restock\nBuy potions", pinned: true });
    expect(matchAccount(entries[0], "potions")).toBe("notes");
    const named = noteEntry({ ...note(-3, "Buy potions"), name: "Shopping" });
    expect(accountName(named)).toBe("Shopping");
    expect(matchAccount(named, "shopping")).toBe("name");
    expect(listEntries([], settings("3"))).toEqual([]);
    expect(inGame(settings("").notes).map(({ id }) => id)).toEqual([-2]);
  });
});

describe("settings saves and loads", () => {
  const disk = { compactMode: false, showAvatars: false, placeId: "1" } as Settings;
  const idle: SettingsSync = { saved: disk, pending: [], ended: 0 };
  const change = (sync: SettingsSync, value: Partial<Settings>): SettingsSync => ({ ...sync, pending: [...sync.pending, value] });

  it("takes a load's settings when no save ran since it started", () => {
    expect(shownSettings(settingsLoaded({ pending: [], ended: 0 }, disk, 0))).toEqual(disk);
    expect(shownSettings(settingsLoaded(idle, { ...disk, placeId: "2" }, 0)).placeId).toBe("2");
  });
  it("keeps a change when a load from before it lands during or after its save", () => {
    const saving = change(idle, { compactMode: true });
    expect(shownSettings(settingsLoaded(saving, disk, 0)).compactMode).toBe(true);
    expect(shownSettings(settingsLoaded(settingsSaveEnded(saving, true), disk, 0)).compactMode).toBe(true);
  });
  it("takes settings changed elsewhere from the first load that starts after the save", () => {
    const saved = settingsSaveEnded(change(idle, { compactMode: true }), true);
    const later = { ...disk, compactMode: true, groups: [] };
    expect(shownSettings(settingsLoaded(saved, later, 0)).groups).toBeUndefined();
    expect(shownSettings(settingsLoaded(saved, later, saved.ended))).toEqual(later);
  });
  it("keeps both of two quick changes", () => {
    let sync = change(change(idle, { compactMode: true }), { showAvatars: true });
    expect(shownSettings(sync)).toMatchObject({ compactMode: true, showAvatars: true });
    sync = settingsSaveEnded(sync, true);
    expect(sync.saved).toMatchObject({ compactMode: true, showAvatars: false });
    expect(settingsSaveEnded(sync, true)).toEqual({ saved: { ...disk, compactMode: true, showAvatars: true }, pending: [], ended: 2 });
  });
  it("drops a failed change without losing the one queued after it", () => {
    const failed = settingsSaveEnded(change(change(idle, { compactMode: true }), { showAvatars: true }), false);
    expect(shownSettings(failed)).toMatchObject({ compactMode: false, showAvatars: true });
    expect(settingsSaveEnded(failed, true).saved).toEqual({ ...disk, showAvatars: true });
  });
});
