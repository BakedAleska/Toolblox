import * as React from "react";
import { AppWindow, PictureInPicture2, Puzzle } from "lucide-react";
import { Component, createContext, useContext, useSyncExternalStore, type ComponentProps, type ComponentType, type ErrorInfo, type ReactNode } from "react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { Input } from "@/components/ui/input";
import { Switch } from "@/components/ui/switch";
import type { ToastKind } from "@/components/ui/toast";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { bridge, describeError } from "@/bridge";
import { edition, hasAccounts } from "@/edition";
import { cn } from "@/lib/utils";
import { AccountCard, AccountName, Avatar, ChoiceRow, EmptyState, Group, IconButton, Modal, Panel, SectionTitle, SettingRow, SliderRow, Spinner, StatTile, SwitchRow, WidgetFrame } from "@/shared";
import { system } from "@/widgets/kit";
import { createShare } from "@/widgets/share";
import type { Account, AppRoute, AppState, LogLevel, WidgetSummary } from "@/types";

const logLevels: LogLevel[] = ["debug", "info", "warn", "error"];

/** Shown when a widget joins in an app without the account manager. */
const JOIN_UNAVAILABLE = `${edition.name} can't join with accounts. Is Toolblox installed for that?`;

/** Core screens a widget can replace. Toolblox Settings can't be replaced. */
export type CoreScreen = "dashboard" | "accounts" | "widgets";

/** Props each slot passes to its contributions. */
export type SlotProps = {
  "accounts.row": { account: Account };
  "accounts.toolbar": Record<string, never>;
  /** The Accounts selection bar, after Join selected. */
  "accounts.selection": Record<string, never>;
  "dashboard.stats": Record<string, never>;
  "dashboard.sections": Record<string, never>;
  "sidebar.footer": { collapsed: boolean };
  /** The header of the widget's own page, in the main window and in its own window. */
  "page.topbar": Record<string, never>;
};
export type SlotName = keyof SlotProps;

type Owned<T> = { widgetId: string; value: T; order: number };
type HostActions = { navigate: (route: AppRoute) => void; notify: (message: string, kind?: ToastKind) => void; refresh: () => Promise<void>; join: (accountIds: number[]) => void };

const screens = new Map<CoreScreen, Owned<ComponentType>>();
const pages = new Map<string, ComponentType>();
const settingsPages = new Map<string, ComponentType>();
const slots = new Map<SlotName, Owned<ComponentType<never>>[]>();
const disposers = new Map<string, (() => void)[]>();
type LoadedModule = { url?: string; sessionId?: string; deactivate?: () => void };
const loaded = new Map<string, LoadedModule>();
const errors = new Map<string, string>();
const listeners = new Set<() => void>();
let version = 0;
let appState: AppState | undefined;
let actions: HostActions | undefined;

const share = createShare(bridge.shareTransport());
share.sync();
window.addEventListener("pagehide", () => loaded.forEach((_, widgetId) => share.clear(widgetId)));

const emit = () => { version += 1; listeners.forEach((listener) => listener()); };
const subscribe = (listener: () => void) => { listeners.add(listener); return () => listeners.delete(listener); };

/** Re-renders when widgets add or remove contributions. */
export const useWidgetRegistry = () => {
  useSyncExternalStore(subscribe, () => version);
  return { screens, pages, settingsPages, slots, errors };
};

/** Keeps the host API's view of app state and actions current. Called by the app shell. */
export const syncWidgetHost = (state: AppState, next: HostActions) => {
  const changed = appState !== state;
  appState = state; actions = next;
  if (changed) emit();
};

const track = (widgetId: string, dispose: () => void) => {
  const list = disposers.get(widgetId) ?? [];
  list.push(dispose); disposers.set(widgetId, list);
  return () => { dispose(); disposers.set(widgetId, (disposers.get(widgetId) ?? []).filter((item) => item !== dispose)); emit(); };
};

/** The widget page being shown, and whether it's in the widget's own window. */
export const WidgetPageContext = createContext<{ widgetId: string; popout: boolean } | undefined>(undefined);

/**
 * Topbar entry that moves the widget's page into its own window, or back to the main window.
 * Renders nothing outside a widget page.
 */
function PopoutButton() {
  const page = useContext(WidgetPageContext);
  if (!page) return null;
  const move = () => (page.popout ? bridge.closeWidgetPopout(page.widgetId) : bridge.openWidgetPopout(page.widgetId))
    .catch((error) => actions?.notify(`The window didn't ${page.popout ? "close" : "open"}. Does retrying help? (${describeError(error)})`, "error"));
  return page.popout
    ? <IconButton label="Return to main window" className="text-muted-foreground" onClick={() => void move()}><AppWindow /></IconButton>
    : <IconButton label="Open in its own window" className="text-muted-foreground" onClick={() => void move()}><PictureInPicture2 /></IconButton>;
}

/**
 * The one mark for anything a widget adds outside its own page: the Widgets icon in a small dot,
 * naming the widget on hover. The host puts it on slot contributions, and widgets use it for
 * what another widget offers in their page.
 */
export function FromWidget({ name, className }: { name: string; className?: string }) {
  return <Tooltip>
    <TooltipTrigger render={<span role="img" aria-label={`From ${name}`} data-from-widget=""
      className={cn("inline-grid size-4 shrink-0 place-items-center rounded-full bg-muted text-muted-foreground ring-1 ring-border only:hidden", className)} />}>
      <Puzzle className="size-2.5" aria-hidden="true" />
    </TooltipTrigger>
    <TooltipContent>From {name}</TooltipContent>
  </Tooltip>;
}

/** Slots placed as blocks rather than inline. `page.topbar` is the widget's own page, so it's unmarked. */
const blockSlots: SlotName[] = ["dashboard.stats", "dashboard.sections"];

/** The app's dialog at the small scale unless the widget passes another. */
const WidgetModal = (props: ComponentProps<typeof Modal>) => <Modal scale="small" {...props} />;

/** Shared UI so widget interfaces match the rest of the app. */
const ui = {
  AccountCard, AccountName, Avatar, Badge, Button, Checkbox, ChoiceRow, DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuTrigger,
  EmptyState, FromWidget, Group, IconButton, Input, Modal: WidgetModal, Panel, PopoutButton, SectionTitle, SettingRow, SliderRow, Spinner, StatTile, Switch, SwitchRow, Tabs, TabsContent, TabsList, TabsTrigger,
  ToggleGroup, ToggleGroupItem, Tooltip, TooltipContent, TooltipTrigger, cn,
  /** The control-surface style for system widgets. See `src/widgets/kit.tsx`. `usePopout` reports whether the page is in the widget's own window. */
  system: { ...system, usePopout: () => useContext(WidgetPageContext)?.popout ?? false },
};

export function createApi(widget: WidgetSummary, sessionId?: string) {
  const id = widget.id;
  const requireState = () => { if (!appState) throw new Error("Toolblox state isn't loaded yet."); return appState; };
  return {
    widget: { id, name: widget.name, version: widget.version },
    React,
    ui,
    getState: requireState,
    /** React hook that re-renders with the latest app state. */
    useAppState: () => { useSyncExternalStore(subscribe, () => version); return requireState(); },
    onStateChange: (listener: (state: AppState) => void) => track(id, subscribe(() => appState && listener(appState))),
    navigate: (route: AppRoute) => actions?.navigate(route),
    notify: (message: string, kind?: ToastKind) => actions?.notify(message, kind),
    refresh: () => actions?.refresh() ?? Promise.resolve(),
    /** Joins with the accounts. An app without the account manager says so instead. */
    join: (accountIds: number[]) => hasAccounts ? actions?.join(accountIds) : actions?.notify(JOIN_UNAVAILABLE, "error"),
    replaceScreen: (screen: CoreScreen, component: ComponentType) => {
      screens.set(screen, { widgetId: id, value: component, order: 0 }); emit();
      return track(id, () => { if (screens.get(screen)?.widgetId === id) screens.delete(screen); });
    },
    registerPage: (component: ComponentType) => {
      pages.set(id, component); emit();
      return track(id, () => pages.delete(id));
    },
    registerSettings: (component: ComponentType) => {
      settingsPages.set(id, component); emit();
      return track(id, () => settingsPages.delete(id));
    },
    addToSlot: <S extends SlotName>(slot: S, component: ComponentType<SlotProps[S]>, options: { order?: number } = {}) => {
      const entry: Owned<ComponentType<never>> = { widgetId: id, value: component as ComponentType<never>, order: options.order ?? 0 };
      slots.set(slot, [...(slots.get(slot) ?? []), entry].sort((a, b) => a.order - b.order)); emit();
      return track(id, () => slots.set(slot, (slots.get(slot) ?? []).filter((item) => item !== entry)));
    },
    /** Adds a stylesheet to the whole app, for example to override theme tokens on `:root`. */
    addStyles: (css: string) => {
      const sheet = new CSSStyleSheet();
      sheet.replaceSync(css);
      document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
      return track(id, () => { document.adoptedStyleSheets = document.adoptedStyleSheets.filter((item) => item !== sheet); });
    },
    /**
     * Values shared with other widgets by topic, in every Toolblox window. A topic is a name the
     * widgets agree on, and its value's shape is up to the widget that reads it. Each widget holds
     * one JSON value per topic, which is removed when the widget unloads.
     */
    share: (() => {
      const get = (topic: string) => share.get(topic).map(({ widgetId, value }) =>
        ({ widgetId, widgetName: appState?.installedWidgets.find((item) => item.id === widgetId)?.name ?? widgetId, value }));
      return {
        /** Sets this widget's value for `topic`, or removes it with `undefined`. */
        set: (topic: string, value: unknown) => share.set(id, topic, value),
        /** Every widget's value for `topic`, this widget's included. */
        get,
        /** Calls `listener` after any shared value changes. Returns a function that stops it. */
        subscribe: (listener: () => void) => track(id, share.subscribe(listener)),
        /** React hook that re-renders with every widget's value for `topic`. */
        use: (topic: string) => { useSyncExternalStore(share.subscribe, share.version); return get(topic); },
      };
    })(),
    /** Writes to the Toolblox log under this widget's ID. Secrets are redacted and lines over 8 KB are cut. */
    log: Object.fromEntries(logLevels.map((level) => [level, (message: string) => bridge.writeLog(level, message, id)])) as Record<LogLevel, (message: string) => Promise<void>>,
    storage: {
      get: () => bridge.getWidgetStore(id),
      set: (value: unknown) => bridge.setWidgetStore(id, value),
    },
    /** Sends a widget IPC request, such as `widgetData.set`, `network.fetch`, or `process.spawn`. */
    request: async (method: string, params: Record<string, unknown> = {}) => {
      if (!sessionId) throw new Error("The widget session isn't open.");
      const response = await bridge.widgetRequest(sessionId, id, { protocol: 1, requestId: crypto.randomUUID(), method, params }) as { result?: unknown; error?: string };
      if (response?.error) throw new Error(response.error);
      return response?.result;
    },
  };
}

export type ToolbloxApi = ReturnType<typeof createApi>;

function unload(widgetId: string) {
  const entry = loaded.get(widgetId);
  try { entry?.deactivate?.(); } catch (error) { void bridge.writeLog("error", `Deactivate failed: ${describeError(error)}`, widgetId); }
  (disposers.get(widgetId) ?? []).forEach((dispose) => dispose());
  disposers.delete(widgetId);
  share.clear(widgetId);
  if (entry?.sessionId) void bridge.closeWidgetSession(entry.sessionId);
  loaded.delete(widgetId);
  errors.delete(widgetId);
  emit();
}

/** Counts syncs, so one that's still loading modules stops when a newer one starts. */
let syncs = 0;

/** Loads modules for enabled widgets, unloads ones that were disabled or removed, and reloads ones whose module URL changed. */
export async function syncWidgetModules(widgets: WidgetSummary[], safeMode: boolean) {
  const sync = ++syncs;
  const wanted = new Map(safeMode ? [] : widgets.filter((widget) => widget.enabled && widget.moduleUrl).map((widget) => [widget.id, widget]));
  for (const [id, entry] of [...loaded]) if (wanted.get(id)?.moduleUrl !== entry.url) unload(id);
  for (const widget of wanted.values()) {
    if (sync !== syncs) return;
    if (loaded.has(widget.id)) continue;
    const entry: LoadedModule = { url: widget.moduleUrl };
    /** Whether the widget was unloaded meanwhile. Closes the session, which may have opened after the unload. */
    const replaced = () => {
      if (loaded.get(widget.id) === entry) return false;
      if (entry.sessionId) void bridge.closeWidgetSession(entry.sessionId);
      return true;
    };
    loaded.set(widget.id, entry);
    try {
      entry.sessionId = (await bridge.openWidget(widget.id, "module").catch(() => undefined))?.sessionId;
      const module = await import(/* @vite-ignore */ widget.moduleUrl!) as { activate?: (api: ToolbloxApi) => unknown; deactivate?: () => void };
      if (replaced()) continue;
      entry.deactivate = module.deactivate;
      await module.activate?.(createApi(widget, entry.sessionId));
    } catch (error) {
      if (replaced()) continue;
      void bridge.writeLog("error", `Module failed to load: ${describeError(error)}`, widget.id);
      errors.set(widget.id, String(error));
      emit();
    }
  }
}

/** Keeps a failing widget contribution from taking down the screen around it. */
export class WidgetBoundary extends Component<{ widgetId: string; children: ReactNode }, { error?: string }> {
  state: { error?: string } = {};
  static getDerivedStateFromError(error: unknown) { return { error: String(error) }; }
  componentDidCatch(error: unknown, info: ErrorInfo) { void bridge.writeLog("error", `Render failed: ${describeError(error)}${info.componentStack ?? ""}`, this.props.widgetId); }
  render() {
    if (!this.state.error) return this.props.children;
    const name = appState?.installedWidgets.find(({ id }) => id === this.props.widgetId)?.name ?? this.props.widgetId;
    return <p className="rounded-lg bg-destructive/10 px-3 py-2 text-xs text-destructive" role="alert">{name} failed to render. Does reinstalling it help? ({this.state.error})</p>;
  }
}

/** The `dashboard.sections` slot and the tiles of sandboxed widgets, at the end of the first page. */
export function WidgetSections({ state }: { state: AppState }) {
  return <>
    <WidgetSlot name="dashboard.sections" props={{}} wrap={(children) => <div className="flex flex-col gap-4">{children}</div>} />
    {state.installedWidgets.filter(({ enabled, hasDashboardTile }) => enabled && hasDashboardTile).map((widget) => <section key={widget.id} className="flex flex-col gap-2">
      <SectionTitle><span className="inline-flex items-center gap-2">{widget.name}<FromWidget name={widget.name} /></span></SectionTitle>
      <WidgetFrame widget={widget} surface="dashboard" title={`${widget.name} dashboard`} />
    </section>)}
  </>;
}

/** Renders every widget contribution for a slot, or only `widgetId`'s when it's set. Outside
 * `page.topbar`, each carries `FromWidget`: after the content in `accounts.row`, where a corner mark
 * would cover text, and at the top-right corner elsewhere. */
export function WidgetSlot<S extends SlotName>({ name, props, widgetId, wrap }: { name: S; props: SlotProps[S]; widgetId?: string; wrap?: (children: ReactNode) => ReactNode }) {
  const { slots: current } = useWidgetRegistry();
  const items = (current.get(name) ?? []).filter((item) => !widgetId || item.widgetId === widgetId);
  if (!items.length) return null;
  const rendered = items.map(({ widgetId, value }, index) => {
    const Contribution = value as ComponentType<SlotProps[S]>;
    const widgetName = appState?.installedWidgets.find(({ id }) => id === widgetId)?.name ?? widgetId;
    return <WidgetBoundary key={`${widgetId}-${index}`} widgetId={widgetId}>
      {name === "page.topbar" ? <Contribution {...props} /> : <span className={cn("relative", blockSlots.includes(name) ? "block" : "inline-flex", name === "accounts.row" && "min-w-0 items-center gap-1.5")}>
        <Contribution {...props} />
        <FromWidget name={widgetName} className={name === "accounts.row" ? undefined : "absolute -top-1 -right-1 z-10"} />
      </span>}
    </WidgetBoundary>;
  });
  return <>{wrap ? wrap(rendered) : rendered}</>;
}
