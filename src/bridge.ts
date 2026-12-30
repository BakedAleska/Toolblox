import { invoke } from "@tauri-apps/api/core";
import { emit, listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { openUrl } from "@tauri-apps/plugin-opener";
import { version } from "../package.json";
import { edition, hasAccounts } from "./edition";
import { accountsForGame, failureReport } from "./logic";
import type { ShareMessage, ShareTransport } from "./widgets/share";
import type { RobloxClient, Account, AppState, CatalogueEntry, LogLevel, OnlineFriend, PlaceMatch, PlayerMatch, Relationship, Settings, SocialAction, StartupStatus, WidgetSummary } from "./types";

const minutesAgo = (minutes: number) => Date.now() - minutes * 60_000;
const demoAccount = (id: number, name: string, displayName: string, extra: Partial<Account> = {}): Account =>
  ({ id, name, displayName, notes: "", addedAt: minutesAgo(60 * 24 * 30), presence: "offline", ...extra });
const demoWidget = (id: string, name: string, description: string, extra: Partial<WidgetSummary> = {}): WidgetSummary =>
  ({ id, name, description, enabled: true, version: "1.0.0", permissions: [], hasSettings: false, hasDashboardTile: false, hasPageFrame: true, hostUrl: "about:blank", ...extra });
const demoEntry = (id: string, name: string, description: string, version: string, permissions: string[] = []): CatalogueEntry =>
  ({ id, name, description, version, permissions, supported: true });

/** Sample data for the browser build and `npm run demo`. It never touches real accounts or files. */
const demoState: AppState = {
  version,
  edition: edition.id,
  channel: edition.id === "canary" ? "canary" : "stable",
  platform: "windows",
  widgetsPath: `C:\\Users\\you\\AppData\\Roaming\\${edition.name}\\widgets`,
  logsPath: `C:\\Users\\you\\AppData\\Local\\${edition.name}\\logs`,
  accounts: hasAccounts ? [
    demoAccount(101, "builderman_alt", "Builder", { presence: "playing", gameName: "Pet Simulator 99", gamePlaceId: 8737899170, lastPlayedAt: minutesAgo(4), lastPlaceId: "8737899170", notes: "Main farming account" }),
    demoAccount(102, "crossroads_fan", "Crossroads Fan", { presence: "playing", gamePlaceId: 1818, lastPlayedAt: minutesAgo(38), lastPlaceId: "1818" }),
    demoAccount(103, "tradebot_03", "tradebot_03", { presence: "warning", sessionExpired: true, lastPlayedAt: minutesAgo(60 * 5), notes: "Trading alt" }),
    demoAccount(104, "weekend_player", "Weekend Player", { lastPlayedAt: minutesAgo(60 * 24 * 3), placeId: "606849621", lastPlaceId: "606849621" }),
    demoAccount(105, "new_account_2026", "Fresh Start", { presence: "playing", inStudio: true, gameName: "Studio - Obby Prototype", gamePlaceId: 76234588566463 }),
    demoAccount(106, "grinder_alt_7", "Grinder", { presence: "warning", lastPlayedAt: minutesAgo(60 * 9) }),
    demoAccount(107, "event_runner", "Event Runner", { lastPlayedAt: minutesAgo(60 * 24 * 6) }),
    demoAccount(108, "quiet_collector", "Collector", { lastPlayedAt: minutesAgo(60 * 24 * 12) }),
  ] : [],
  installedWidgets: [
    demoWidget("trade-tracker", "Trade Tracker", "Logs trades per account and shows value changes over time.", { version: "1.2.0", permissions: ["accounts.read.basic", "widgetData.read", "widgetData.write"], hasSettings: true }),
    demoWidget("server-hopper", "Server Hopper", "Finds a new server and moves selected accounts to it.", { version: "2.1.0", availableVersion: "2.2.0", permissions: ["accounts.read.basic", "roblox.status"], availablePermissions: ["accounts.read.basic", "roblox.status", "roblox.join"] }),
    demoWidget("afk-guard", "AFK Guard", "Keeps idle accounts from being disconnected for inactivity.", { enabled: false, version: "0.9.1", permissions: ["process.spawn"] }),
  ],
  widgetErrors: ["afk-guard: the package signature doesn't match the catalogue. Reinstall it?"],
  catalogue: [
    demoEntry("quest-planner", "Quest Planner", "Tracks daily quests for every account in one checklist.", "1.3.0", ["accounts.read.basic", "widgetData.read", "widgetData.write"]),
    demoEntry("friend-finder", "Friend Finder", "Shows which accounts share a server with their friends.", "0.4.2", ["accounts.read.basic", "roblox.status"]),
    demoEntry("launch-scheduler", "Launch Scheduler", "Joins selected accounts at scheduled times, such as before a daily event.", "1.0.0", ["accounts.read.basic", "roblox.join"]),
    demoEntry("fps-unlocker", "FPS Unlocker", "Raises the Roblox frame rate cap using a bundled helper.", "3.0.1", ["process.spawn"]),
    demoEntry("price-checker", "Price Checker", "Looks up item values from a community price list.", "2.5.0", ["network.fetch"]),
    demoEntry("session-notes", "Session Notes", "Keeps notes for each account and requires no permissions.", "1.1.0"),
  ],
  settings: {
    sidebarPosition: "left",
    themeMode: "system",
    showAvatars: true,
    compactMode: false,
    sortOrder: "last_played",
    placeId: "",
    multiInstance: false,
    autoRejoin: false,
    openOnLaunch: false,
    runInBackground: true,
    askDestination: false,
    minimizeOnJoin: false,
    notifyOnDrop: false,
    alwaysOnTop: false,
    showAnimations: true,
    ignoreReducedMotion: false,
    reduceToasts: false,
    friendsSource: "pinned",
    widgetsOpenInstalled: false,
    groups: [{ id: "demo-farm", name: "Farming alts", accountIds: [101, 106, 108, 107], pinned: true, placeId: "8737899170", notes: "Pet Simulator grind" }],
    tags: [{ id: "demo-main", name: "Main", color: "green", accountIds: [101] }, { id: "demo-trade", name: "Trading", color: "blue", accountIds: [103, 101] }],
    notes: [{ id: -1, text: "Restock potions before the weekend event", pinned: true, tagIds: ["demo-trade"], addedAt: minutesAgo(20) }],
    accountOrders: {},
  },
  safeMode: false,
  popouts: [],
  recentPlaces: [
    { placeId: "8737899170", name: "Pet Simulator 99" },
    { placeId: "606849621", name: "Jailbreak" },
    { placeId: "1818", name: "Classic: Crossroads" },
  ],
};

/** `?showcase`, for the website preview: whether to limit the sample data to shipped features. */
const showcase = typeof window !== "undefined" && new URLSearchParams(window.location.search).has("showcase");

/** Sample data for an app without the account manager. The showcase has only published widgets. */
if (!hasAccounts) {
  demoState.recentPlaces = [];
  demoState.widgetErrors = [];
  Object.assign(demoState.settings, { multiInstance: true, groups: [], tags: [], notes: [] });
  const autoclicker = demoWidget("autoclicker", "Autoclicker", "Clicks at a set rate while turned on with keybinds, and shows an indicator on screen.", { version: "1.20.4", permissions: ["process.spawn"] });
  const rogueLineage = demoEntry("rogue_lineage", "Rogue Lineage", "Shows mana as a percentage, counts down skill cooldowns, and automates snap training and blacksmithing.", "1.5.1", ["process.spawn"]);
  demoState.installedWidgets = showcase ? [autoclicker] : [
    autoclicker,
    demoWidget("price-checker", "Price Checker", "Looks up item values from a community price list.", { version: "2.4.0", availableVersion: "2.5.0", permissions: ["network.fetch"], availablePermissions: ["network.fetch"] }),
    demoWidget("raid-timer", "Raid Timer", "Counts down to the next raid and plays a sound when it starts.", { enabled: false }),
  ];
  demoState.catalogue = showcase ? [rogueLineage] : [
    rogueLineage,
    demoEntry("quest-planner", "Quest Planner", "Tracks daily quests in one checklist.", "1.3.0"),
    demoEntry("fps-unlocker", "FPS Unlocker", "Raises the Roblox frame rate cap using a bundled helper.", "3.0.1", ["process.spawn"]),
  ];
}

/** The accounts in the showcase are Roblox developers with their real user IDs, each with their
 * best-known game, in a fixed order. */
if (hasAccounts && showcase) {
  const places = [
    { placeId: "4924922222", name: "Brookhaven 🏡RP" },
    { placeId: "1537690962", name: "Bee Swarm Simulator" },
    { placeId: "503506257", name: "Tales from the Valley" },
    { placeId: "142823291", name: "Murder Mystery 2" },
    { placeId: "13822889", name: "Lumber Tycoon 2" },
  ];
  const developer = (id: number, name: string, place: number, minutes: number, playing: boolean) => {
    const { placeId, name: gameName } = places[place];
    return demoAccount(id, name, name, { placeId, lastPlaceId: placeId, lastPlayedAt: minutesAgo(minutes), ...playing && { presence: "playing" as const, gameName, gamePlaceId: Number(placeId) } });
  };
  demoState.accounts = [
    developer(60596019, "Wolfpaq", 0, 4, true),
    developer(1912490, "Onett", 1, 17, true),
    developer(4416634, "Arch_Mage", 2, 38, true),
    developer(1848960, "Nikilis", 3, 60 * 5, false),
    developer(1320922, "Defaultio", 4, 60 * 24 * 3, false),
  ];
  demoState.installedWidgets = [
    demoWidget("hello_world", "Hello, world!", "The example widget in development builds. Start a new widget from it.", {
      hasPageFrame: false,
      moduleUrl: new URL("../examples/hello_world/main.js", import.meta.url).href,
      bannerUrl: new URL("../examples/hello_world/banner.gif", import.meta.url).href,
    }),
  ];
  demoState.widgetErrors = [];
  demoState.catalogue = [];
  demoState.recentPlaces = places;
  demoState.settings.placeId = places[0].placeId;
}

const demoStores = new Map<string, unknown>();

const demoPlayers: PlayerMatch[] = [
  { id: 156, name: "builderman", displayName: "builderman", verified: true },
  { id: 201, name: "obby_runner", displayName: "Obby Runner", verified: false },
  { id: 204, name: "builder_fan", displayName: "Builder Fan", verified: false },
];
const demoRelationships = new Map<string, Relationship>();
const demoRelationship = (accountId: number, userId: number) => {
  const key = `${accountId}:${userId}`;
  if (!demoRelationships.has(key)) demoRelationships.set(key, { friend: userId === 201 ? "friends" : "none", following: false, blocked: false });
  return demoRelationships.get(key)!;
};
const demoSocial: Record<SocialAction, Partial<Relationship>> = {
  requestFriend: { friend: "requestSent" }, acceptFriend: { friend: "friends" }, declineFriend: { friend: "none" }, unfriend: { friend: "none" },
  follow: { following: true }, unfollow: { following: false }, block: { blocked: true, friend: "none", following: false }, unblock: { blocked: false },
};

let demoTheme = "";
/** Open Roblox clients in the sample data. */
let demoClients: RobloxClient[] = [{ pid: 3, openSeconds: 7_460 }, { pid: 2, openSeconds: 2_280 }, { pid: 1, openSeconds: 40 }];

/** Saves the demo theme as a download, standing in for the Downloads folder. */
const downloadDemoTheme = () => {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([demoTheme], { type: "text/css" }));
  link.download = `${edition.name} theme.css`;
  link.click();
  URL.revokeObjectURL(link.href);
  return link.download;
};

const rememberDemoPlace = (placeId: string) => {
  const existing = demoState.recentPlaces.find((place) => place.placeId === placeId);
  demoState.recentPlaces = [existing || { placeId }, ...demoState.recentPlaces.filter((place) => place.placeId !== placeId)].slice(0, 5);
};

const isTauri = () => "__TAURI_INTERNALS__" in window && import.meta.env.MODE !== "demo";
const copy = <T,>(value: T): T => structuredClone(value);

/** True when the app runs on sample data instead of the Rust host. */
export const isDemo = () => !isTauri();

/** The widget ID when this window is a widget popout, labelled `popout-<id>`. */
export const popoutWidgetId = () => {
  if (!isTauri()) return undefined;
  const label = getCurrentWindow().label;
  return label.startsWith("popout-") ? label.slice("popout-".length) : undefined;
};

export type UpdaterScenario = "update" | "failure";
const scenarioKey = "toolblox-demo-updater";

const readScenario = (): { scenario: UpdaterScenario; startedAt: number } | undefined => {
  try { return JSON.parse(sessionStorage.getItem(scenarioKey) || "null") || undefined; }
  catch { return undefined; }
};
const writeScenario = (scenario: UpdaterScenario) => {
  try { sessionStorage.setItem(scenarioKey, JSON.stringify({ scenario, startedAt: Date.now() })); }
  catch { /* Previews are optional. */ }
};

/** Replays the startup update screens with sample timing. Demo builds only. */
export const previewUpdater = (scenario: UpdaterScenario) => { writeScenario(scenario); window.location.reload(); };

const demoStartupStatus = (): StartupStatus => {
  const current = readScenario();
  if (!current) return { phase: "ready" };
  const elapsed = Date.now() - current.startedAt;
  if (elapsed < 2000) return { phase: "checking" };
  if (current.scenario === "failure") return { phase: "failed", message: "The update server couldn't be reached. Is the connection working?" };
  if (elapsed < 6000) return { phase: "installing", version };
  sessionStorage.removeItem(scenarioKey);
  return { phase: "ready" };
};

const demoLog = [
  `2026-09-24T18:02:11.412Z INFO  toolblox: ${edition.name} ${version} (debug) starting on windows x86_64`,
  "2026-09-24T18:02:11.530Z DEBUG startup: Debug build: the update check is skipped",
  ...hasAccounts ? [
    "2026-09-24T18:04:37.020Z INFO  app_commands: Joining place 8737899170 as account 101",
    "2026-09-24T18:09:52.781Z INFO  auto_rejoin: Account 101 left its game",
    "2026-09-24T18:09:53.104Z INFO  auto_rejoin: Auto-rejoined account 101",
  ] : [],
  `2026-09-24T18:12:40.655Z WARN  widget:${hasAccounts ? "trade_tracker" : "price_checker"}: Request network.fetch failed: The widget network request failed. Is the connection working?`,
];

/** Formats an error with its stack when there is one. */
export const describeError = (error: unknown) => error instanceof Error ? error.stack || `${error.name}: ${error.message}` : String(error);

/** Writes a record to the Toolblox log, under a widget when `widgetId` is set. Never rejects. */
export const writeLog = (level: LogLevel, message: string, widgetId?: string): Promise<void> => {
  if (!isTauri()) { console[level === "debug" ? "debug" : level](widgetId ? `[${widgetId}] ${message}` : message); return Promise.resolve(); }
  return invoke<void>("write_log", { level, message, widgetId: widgetId ?? null }).catch(() => undefined);
};

/** Runs a Rust command, or the demo implementation on sample data. Failures are logged and rethrown. */
async function call<T>(command: string, args: Record<string, unknown>, demo: () => T): Promise<T> {
  if (!isTauri()) return copy(demo());
  try { return await invoke<T>(command, args); }
  catch (error) { void writeLog("warn", `Command ${command} failed: ${describeError(error)}`); throw error; }
}

/** The account manager's commands. An app without it leaves them out of its bundle, and calls none of them. */
const accountBridge = {
  /** Opens the Roblox sign-in. With `expectedAccountId`, only that account is accepted. */
  beginRobloxLogin: (expectedAccountId?: number) =>
    call<Account>("begin_roblox_login", { expectedAccountId: expectedAccountId ?? null }, () => {
      const existing = demoState.accounts.find(({ id }) => id === expectedAccountId);
      if (existing) { existing.sessionExpired = false; return existing; }
      const account: Account = {
        id: Date.now(),
        name: `demo_user_${demoState.accounts.length + 1}`,
        displayName: `Demo User ${demoState.accounts.length + 1}`,
        notes: "",
        addedAt: Date.now(),
        presence: "offline",
      };
      demoState.accounts.push(account);
      return account;
    }),

  /** Saves an account's note for the game at `placeId`, or its general note without one. */
  updateAccountNotes: (accountId: number, notes: string, placeId?: string) =>
    call<void>("update_account_notes", { accountId, notes, placeId: placeId ?? null }, () => {
      const account = demoState.accounts.find(({ id }) => id === accountId);
      if (!account) return;
      if (!placeId) account.notes = notes;
      else { const { [placeId]: _, ...rest } = account.gameNotes ?? {}; account.gameNotes = notes ? { ...rest, [placeId]: notes } : rest; }
    }),

  removeAccount: (accountId: number) =>
    call<void>("remove_account", { accountId }, () => {
      demoState.accounts = demoState.accounts.filter(({ id }) => id !== accountId);
    }),

  joinAccounts: (accountIds: number[], placeId?: string) =>
    call<void>("join_accounts", { accountIds, placeId: placeId ?? null }, () => {
      for (const account of demoState.accounts) {
        if (!accountIds.includes(account.id)) continue;
        account.lastPlayedAt = Date.now();
        const target = placeId || accountsForGame([account], demoState.settings)[0].placeId || demoState.settings.placeId || undefined;
        if (target?.startsWith("@")) { account.presence = "playing"; continue; }
        account.lastPlaceId = target;
        if (!account.lastPlaceId) continue;
        account.presence = "playing";
        account.gamePlaceId = Number(account.lastPlaceId);
        account.gameName = demoState.recentPlaces.find((place) => place.placeId === account.lastPlaceId)?.name;
      }
    }),

  placeExists: (placeId: string) => call<boolean>("place_exists", { placeId }, () => true),

  /** Icon URLs for the recent games, by place ID. Games without a loaded icon are left out. */
  getRecentPlaceIcons: () => call<Record<string, string>>("get_recent_place_icons", {}, () => ({})),

  searchPlaces: (query: string) =>
    call<PlaceMatch[]>("search_places", { query }, () => demoState.recentPlaces
      .filter((place) => place.name?.toLowerCase().includes(query.trim().toLowerCase()))
      .map((place, index) => ({ placeId: place.placeId, name: place.name ?? "", playerCount: 12_000 >> index, upVotes: 90 - index * 10, downVotes: 10 + index * 10,
        creatorName: "Demo Studio", creatorVerified: index === 0, visits: 68_648_562 >> index,
        favorites: 172_633 >> index, updated: new Date(minutesAgo(90)).toISOString(), genre: "Action RPG", maturity: "minimal" }))),

  /** Players whose username or display name matches, an exact username first. */
  searchPlayers: (query: string) =>
    call<PlayerMatch[]>("search_players", { query }, () => {
      const text = query.trim().replace(/^@/, "").toLowerCase();
      return text ? demoPlayers.filter((player) => `${player.name} ${player.displayName}`.toLowerCase().includes(text)) : [];
    }),

  /** An account's friend, follow, and block status with a player. */
  getRelationship: (accountId: number, userId: number) =>
    call<Relationship>("get_relationship", { accountId, userId }, () => demoRelationship(accountId, userId)),

  /** Sends a friend request, follows, blocks, or undoes one of these, as an account. */
  changeRelationship: (accountId: number, userId: number, action: SocialAction) =>
    call<void>("change_relationship", { accountId, userId, action }, () => { Object.assign(demoRelationship(accountId, userId), demoSocial[action]); }),

  /** Opens a player's Roblox profile in a window signed in as an account, where Roblox shows its own verification checks. */
  openRobloxProfile: (accountId: number, userId: number) =>
    call<void>("open_roblox_profile", { accountId, userId }, () => { window.open(`https://www.roblox.com/users/${userId}/profile`, "_blank", "noopener"); }),

  /** The account's online friends, in-game friends first. */
  getOnlineFriends: (accountId: number) =>
    call<OnlineFriend[]>("get_online_friends", { accountId }, () => [
      { id: 201, name: "obby_runner", displayName: "Obby Runner", inGame: true, inStudio: false, gameName: "Pet Simulator 99" },
      { id: 202, name: "studio_sam", displayName: "Studio Sam", inGame: true, inStudio: true, gameName: "Studio - Obby Prototype" },
      { id: 203, name: "quiet_friend", displayName: "Quiet Friend", inGame: false, inStudio: false },
    ]),

  forgetRecentPlace: (placeId: string) =>
    call<void>("forget_recent_place", { placeId }, () => {
      demoState.recentPlaces = demoState.recentPlaces.filter((place) => place.placeId !== placeId);
    }),

  /** Sets or clears where an account joins while `game` is the default destination, or while no game is. */
  setAccountPlace: (accountId: number, placeId: string | null, game?: string) =>
    call<void>("set_account_place", { accountId, placeId, game: game ?? null }, () => {
      const account = demoState.accounts.find(({ id }) => id === accountId);
      if (account && !game) account.placeId = placeId || undefined;
      else if (account && game) { const { [game]: _, ...rest } = account.gamePlaces ?? {}; account.gamePlaces = placeId ? { ...rest, [game]: placeId } : rest; }
      if (placeId) rememberDemoPlace(placeId);
    }),

  /** Pins an account to the dashboard, or unpins it, while `game` is the default destination, or while no game is. */
  setAccountPinned: (accountId: number, pinned: boolean, game?: string) =>
    call<void>("set_account_pinned", { accountId, pinned, game: game ?? null }, () => {
      const account = demoState.accounts.find(({ id }) => id === accountId);
      if (account && !game) account.pinned = pinned;
      else if (account && game) account.pinnedGames = [...(account.pinnedGames ?? []).filter((id) => id !== game), ...pinned ? [game] : []];
    }),
};

export const bridge = {
  /** Whether this launch is the first since an update. Only the first call returns true. */
  takeUpdated: () => call<boolean>("take_updated", {}, () => false),
  startupStatus: () => call<StartupStatus>("startup_status", {}, demoStartupStatus),
  retryStartupUpdate: () => call<void>("retry_startup_update", {}, () => writeScenario("update")),
  quitStartup: () => call<void>("quit_startup", {}, () => { sessionStorage.removeItem(scenarioKey); window.location.reload(); }),
  getAppState: () => call<AppState>("get_app_state", {}, () => demoState),

  ...(hasAccounts ? accountBridge : {}) as typeof accountBridge,

  saveSettings: (settings: Settings) =>
    call<void>("save_settings", { settings }, () => {
      if (settings.placeId && settings.placeId !== demoState.settings.placeId) rememberDemoPlace(settings.placeId);
      demoState.settings = copy(settings);
    }),

  installWidget: (entry: CatalogueEntry) =>
    call<void>("install_widget", { widgetId: entry.id }, () => {
      demoState.installedWidgets.push({
        ...entry,
        enabled: true,
        hasSettings: false,
        hasDashboardTile: false,
        hasPageFrame: true,
        hostUrl: "about:blank",
      });
      demoState.catalogue = demoState.catalogue.filter(({ id }) => id !== entry.id);
    }),

  setWidgetEnabled: (widgetId: string, enabled: boolean) =>
    call<void>("set_widget_enabled", { widgetId, enabled }, () => {
      const widget = demoState.installedWidgets.find(({ id }) => id === widgetId);
      if (widget) widget.enabled = enabled;
    }),

  updateWidget: (widgetId: string) => call<void>("update_widget", { widgetId }, () => undefined),

  uninstallWidget: (widgetId: string) =>
    call<void>("uninstall_widget", { widgetId }, () => {
      demoState.installedWidgets = demoState.installedWidgets.filter(({ id }) => id !== widgetId);
    }),

  retryCatalogue: () => call<void>("retry_catalogue", {}, () => undefined),
  openExternal: (url: string) => isTauri() ? openUrl(url) : Promise.resolve(window.open(url, "_blank", "noopener,noreferrer")).then(() => undefined),
  openWidget: (widgetId: string, surface: "main" | "settings" | "dashboard" | "module" = "main") => call<{ sessionId: string; url: string }>("open_widget", { widgetId, surface }, () => ({ sessionId: crypto.randomUUID(), url: "about:blank" })),
  /** Opens a module widget in its own window, or shows that window when it's open. */
  openWidgetPopout: (widgetId: string) => call<void>("open_widget_popout", { widgetId }, () => undefined),
  /** Closes a widget's own window, which returns the widget to the main window. */
  closeWidgetPopout: (widgetId: string) => call<void>("close_widget_popout", { widgetId }, () => undefined),
  /** Cancels the joins in progress for `accountIds`, or all of them. Accounts already in Roblox stay in game. */
  cancelJoin: (accountIds?: number[]) => call<void>("cancel_join", { accountIds: accountIds ?? null }, () => undefined),
  /** Calls `listener` with the number of the account being joined and the total. Returns a function that stops listening. */
  onJoinProgress: (listener: (progress: { done: number; total: number }) => void) => {
    if (!isTauri()) return () => {};
    const stop = listen<{ done: number; total: number }>("join-progress", (event) => listener(event.payload));
    return () => void stop.then((unlisten) => unlisten());
  },
  /** Calls `listener` with the open popouts' widget IDs whenever one opens or closes. Returns a function that stops listening. */
  onPopoutsChanged: (listener: (widgetIds: string[]) => void) => {
    if (!isTauri()) return () => {};
    const stop = listen<string[]>("widget-popouts-changed", (event) => listener(event.payload));
    return () => void stop.then((unlisten) => unlisten());
  },
  /** Carries values widgets share between every window with app events. The browser build has one window. */
  shareTransport: (): ShareTransport => {
    if (isTauri()) return { send: (message) => void emit("widget-share", message), listen: (listener) => void listen<ShareMessage>("widget-share", (event) => listener(event.payload)) };
    const listeners: ((message: ShareMessage) => void)[] = [];
    return { send: (message) => listeners.forEach((listener) => listener(message)), listen: (listener) => void listeners.push(listener) };
  },
  /** Calls `listener` after the catalogue reloads, or a development build reinstalls widgets from the working tree. Returns a function that stops listening. */
  onWidgetsChanged: (listener: () => void) => {
    if (!isTauri()) return () => {};
    const stop = listen("widgets-changed", () => listener());
    return () => void stop.then((unlisten) => unlisten());
  },
  getWidgetStore: (widgetId: string) => call<unknown>("get_widget_store", { widgetId }, () => demoStores.get(widgetId) ?? null),
  setWidgetStore: (widgetId: string, value: unknown) => call<void>("set_widget_store", { widgetId, value }, () => { demoStores.set(widgetId, copy(value)); }),
  /** Turns the window into the mini window, `height` pixels tall, or restores it with `null`. */
  setMiniWindow: (height: number | null) => call<void>("set_mini_window", { height }, () => undefined),
  /** Moves the window with the pointer. The mini window has no title bar. */
  startWindowDrag: () => call<void>("start_window_drag", {}, () => undefined),
  /** Shows a system notification. Used for messages while the mini window is open. */
  showNotification: (title: string, body: string) => call<void>("show_notification", { title, body }, () => undefined),
  /** Resizes the window to the default aspect ratio, leaving fullscreen or maximized first. */
  snapWindow: () => call<void>("snap_window", {}, () => undefined),
  restartApp: (safeMode: boolean) => call<void>("restart_app", { safeMode }, () => { demoState.safeMode = safeMode; window.location.reload(); }),
  readLog: (lines?: number) => call<string>("read_log", { lines: lines ?? null }, () => demoLog.slice(-(lines ?? 300)).join("\n")),
  /** Every line of the current and rotated log files, oldest first. */
  readFullLog: () => call<string>("read_log", { lines: null, all: true }, () => demoLog.join("\n")),
  openLogFolder: () => call<void>("open_log_folder", {}, () => undefined),
  openDataFolder: () => call<void>("open_data_folder", {}, () => undefined),
  /** Closes every running Roblox client, force-closing any that don't respond, and returns how many were running. */
  closeAllClients: () => call<number>("close_all_clients", {}, () => demoClients.splice(0).length),
  /** The running Roblox clients, the longest open first. */
  robloxClients: () => call<RobloxClient[]>("roblox_clients", {}, () => [...demoClients]),
  /** Brings a client's window to the front. Windows only. */
  showClient: (pid: number) => call<void>("show_client", { pid }, () => undefined),
  closeClient: (pid: number) => call<void>("close_client", { pid }, () => { demoClients = demoClients.filter((client) => client.pid !== pid); }),
  /** Opens one more Roblox client, signed in as Roblox itself remembers. */
  openRobloxClient: () => call<void>("open_roblox_client", {}, () => { demoClients.push({ pid: Date.now(), openSeconds: 0 }); }),
  writeLog,
  /** The custom theme CSS. */
  getTheme: () => call<string>("get_theme", {}, () => demoTheme),
  /** Validates and saves the custom theme CSS. */
  saveTheme: (css: string) => call<void>("save_theme", { css }, () => { demoTheme = css; }),
  /** Inlines the local CSS files that theme CSS imports and embeds the files its `url()`s name. */
  embedThemeFiles: (css: string) => call<string>("embed_theme_files", { css }, () => css),
  /** Writes the saved theme to a CSS file in Downloads and returns its path. */
  exportTheme: () => call<string>("export_theme", {}, downloadDemoTheme),
  closeWidgetSession: (sessionId: string) => call<void>("close_widget_session", { sessionId }, () => undefined),
  widgetRequest: (sessionId: string, widgetId: string, message: unknown) => call<unknown>("widget_request", { sessionId, widgetId, message: JSON.stringify(message) }, () => ({ protocol: 1, requestId: "demo", result: null })),
};

/** Copies `error` with the app version, platform, and last 200 log lines, for a bug report. The
 * log is already redacted. A log that can't be read is noted in the report instead. */
export const copyFailureReport = async (error: string) => {
  const log = await bridge.readLog(200).catch((reason) => `The log couldn't be read. (${describeError(reason)})`);
  const platform = /Mac/i.test(navigator.userAgent) ? "macOS" : "Windows";
  await navigator.clipboard.writeText(failureReport(error, version, platform, log));
};
