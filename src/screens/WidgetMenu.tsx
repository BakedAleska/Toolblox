import { Power, PowerOff, Settings as SettingsIcon, Trash2 } from "lucide-react";
import { Fragment, useRef, useState, type ReactNode } from "react";
import { ContextMenu, ContextMenuContent, ContextMenuItem, ContextMenuSeparator, ContextMenuTrigger } from "@/components/ui/context-menu";
import { DropdownMenuItem, DropdownMenuSeparator } from "@/components/ui/dropdown-menu";
import { bridge } from "@/bridge";
import { failure, permissionSummary, type ScreenProps } from "@/shared";
import { useWidgetRegistry } from "@/widgets/host";
import type { AppRoute, CatalogueEntry, WidgetSummary } from "@/types";

export type WidgetAction = { id: "settings" | "toggle" | "uninstall"; label: string; icon: ReactNode; danger?: boolean; run: () => void };
/** Runs a widget action, refreshes the app, and reports a failure with `message` or a success with `success`. */
export type WidgetRunner = (widgetId: string, action: () => Promise<void>, message: string, success?: string) => Promise<void>;

/** Whether a widget has a tab in Settings: its own settings, or a note that it's in its own window. */
export function useWidgetHasSettings(state: ScreenProps["state"]) {
  const { settingsPages } = useWidgetRegistry();
  return (widget: WidgetSummary) => widget.enabled && !state.safeMode
    && (widget.hasSettings || settingsPages.has(widget.id) || state.popouts.includes(widget.id));
}

/** Settings, enable or disable, and uninstall, as every widget menu lists them. */
export function useWidgetActions({ state, navigate, confirm }: Pick<ScreenProps, "state" | "navigate" | "confirm">, run: WidgetRunner) {
  const hasSettings = useWidgetHasSettings(state);
  return (widget: WidgetSummary): WidgetAction[] => [
    ...(hasSettings(widget) ? [{ id: "settings" as const, label: "Settings", icon: <SettingsIcon />, run: () => navigate(`/widgets/${widget.id}/settings`) }] : []),
    {
      id: "toggle", label: widget.enabled ? "Disable" : "Enable", icon: widget.enabled ? <PowerOff /> : <Power />,
      run: () => void run(widget.id, () => bridge.setWidgetEnabled(widget.id, !widget.enabled), `${widget.name} couldn't be ${widget.enabled ? "disabled" : "enabled"}.`, `${widget.name} ${widget.enabled ? "disabled" : "enabled"}.`),
    },
    {
      id: "uninstall", label: "Uninstall", icon: <Trash2 />, danger: true,
      run: () => confirm({ scale: "small", title: `Uninstall ${widget.name}?`, message: "This removes the widget and its settings from this device.", action: "Uninstall", danger: true, run: () => run(widget.id, () => bridge.uninstallWidget(widget.id), `${widget.name} couldn't be uninstalled.`, `${widget.name} uninstalled.`) }),
    },
  ];
}

/** What the installed widgets in the app's navigation do. */
export function useWidgetNavigation(props: ScreenProps, route: AppRoute) {
  const { navigate, refresh, notify, done, confirm } = props;
  const actions = useWidgetActions(props, async (_id, action, message, success) => {
    try { await action(); if (success) done(success); await refresh(); }
    catch (error) { notify(failure(`${message} Does retrying help?`, error)); }
  });
  /** Asks to enable a disabled widget, then opens its page. */
  const enableAndOpen = (widget: WidgetSummary) => confirm({ scale: "small", title: `Enable ${widget.name}?`, message: "This widget is disabled. Enabling it opens its page.", action: "Enable", run: async () => {
    try { await bridge.setWidgetEnabled(widget.id, true); await refresh(); navigate(`/widgets/${widget.id}`); }
    catch (error) { notify(failure(`${widget.name} couldn't be enabled. Does retrying help?`, error)); }
  } });
  /** The page shown before the last first click on a row, which a double-click returns to. */
  const cameFrom = useRef<AppRoute>(route);
  /** Leaves a widget's page, which the first click opened, and disables the widget. */
  const disable = (widget: WidgetSummary) => {
    const page = `/widgets/${widget.id}`;
    navigate(cameFrom.current === page || cameFrom.current.startsWith(`${page}/`) ? "/widgets" : cameFrom.current);
    actions(widget).find(({ id }) => id === "toggle")?.run();
  };
  return { actions, enableAndOpen, disable, cameFrom };
}

const declared = (permissions?: string[]) => permissions?.length ? `Declared permissions: ${permissionSummary(permissions)}. Toolblox reviews widgets before listing them.` : "Declares no special permissions. Toolblox reviews widgets before listing them.";

/** What the Widgets page does: installing, updating, and the menu actions, with the IDs of the widgets being changed. */
export function useWidgetLibrary({ state, refresh, navigate, notify, done, confirm }: ScreenProps) {
  const [working, setWorking] = useState<Set<string>>(new Set());
  const run: WidgetRunner = async (id, action, message, success) => {
    setWorking((current) => new Set(current).add(id));
    try { await action(); if (success) done(success); await refresh(); }
    catch (error) { notify(failure(`${message} Does retrying help?`, error)); }
    finally { setWorking((current) => { const next = new Set(current); next.delete(id); return next; }); }
  };
  return {
    working,
    actions: useWidgetActions({ state, navigate, confirm }, run),
    install: (entry: CatalogueEntry) => confirm({ scale: "small", title: `Install ${entry.name}?`, message: declared(entry.permissions), action: "Install", run: () => run(entry.id, () => bridge.installWidget(entry), `${entry.name} couldn't be installed.`, `${entry.name} installed.`) }),
    toggle: (widget: WidgetSummary, enabled: boolean) => void run(widget.id, () => bridge.setWidgetEnabled(widget.id, enabled), `${widget.name} couldn't be ${enabled ? "enabled" : "disabled"}.`, `${widget.name} ${enabled ? "enabled" : "disabled"}.`),
    update: (widget: WidgetSummary) => confirm({ scale: "small", title: `Update ${widget.name}?`, message: declared(widget.availablePermissions), action: "Update", run: () => run(widget.id, () => bridge.updateWidget(widget.id), `${widget.name} couldn't be updated.`, `${widget.name} updated to v${widget.availableVersion}.`) }),
    retryCatalogue: () => void run("catalogue", () => bridge.retryCatalogue(), "The catalogue couldn't be refreshed.", "Catalogue refreshed."),
  };
}

function items(actions: WidgetAction[], Item: typeof ContextMenuItem | typeof DropdownMenuItem, Separator: typeof ContextMenuSeparator | typeof DropdownMenuSeparator) {
  return actions.map((action) => <Fragment key={action.id}>
    {action.danger && <Separator />}
    <Item variant={action.danger ? "destructive" : "default"} onClick={action.run}>{action.icon}{action.label}</Item>
  </Fragment>);
}

/** Opens the widget's actions when `children` is right-clicked. */
export function WidgetContextMenu({ actions, children }: { actions: WidgetAction[]; children: ReactNode }) {
  return <ContextMenu>
    <ContextMenuTrigger className="contents">{children}</ContextMenuTrigger>
    <ContextMenuContent className="min-w-40">{items(actions, ContextMenuItem, ContextMenuSeparator)}</ContextMenuContent>
  </ContextMenu>;
}

/** The widget's actions as dropdown menu items. */
export function WidgetMenuItems({ actions }: { actions: WidgetAction[] }) {
  return <>{items(actions, DropdownMenuItem, DropdownMenuSeparator)}</>;
}
