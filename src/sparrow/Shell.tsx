import { AppWindow, CircleArrowUp, House, Monitor, Moon, Proportions, Puzzle, Settings as SettingsIcon, Sun, TriangleAlert } from "lucide-react";
import { createContext, useCallback, useContext, useEffect, useRef, useState, type ComponentProps, type ReactNode } from "react";
import { bridge, isDemo } from "@/bridge";
import { Tooltip, TooltipContent, TooltipTrigger } from "@/components/ui/tooltip";
import { cn } from "@/lib/utils";
import { WidgetContextMenu, useWidgetNavigation } from "@/screens/WidgetMenu";
import { WidgetLogo, type ScreenProps } from "@/shared";
import { unboxed } from "@/sparrow/Screen";
import { WidgetSlot, useWidgetRegistry } from "@/widgets/host";
import type { AppRoute, RobloxClient, ThemeMode } from "@/types";

type ShellProps = ScreenProps & { route: AppRoute };

/** Milliseconds between looks at the open clients. Each one starts a process on Windows. */
const CLIENT_INTERVAL = 5_000;

/** The open Roblox clients, refreshed while the window is visible, and a function that refreshes
 * them now. `undefined` until the first answer, and while they can't be listed. */
function useOpenClients() {
  const [open, setOpen] = useState<RobloxClient[]>();
  const newest = useRef(0);
  const refresh = useCallback(async () => {
    const id = ++newest.current;
    const next = await bridge.robloxClients().catch(() => undefined);
    if (id === newest.current) setOpen(next);
  }, []);
  useEffect(() => {
    const whenVisible = () => { if (document.visibilityState === "visible") void refresh(); };
    whenVisible();
    const timer = window.setInterval(whenVisible, CLIENT_INTERVAL);
    document.addEventListener("visibilitychange", whenVisible);
    return () => { newest.current += 1; window.clearInterval(timer); document.removeEventListener("visibilitychange", whenVisible); };
  }, [refresh]);
  return [open, refresh] as const;
}

const ClientsContext = createContext<ReturnType<typeof useOpenClients>>([undefined, async () => undefined]);
/** The open clients, and a function that refreshes them. */
export const useClients = () => useContext(ClientsContext);

/** Sparrow's window: an icon-only sidebar and a status bar around the current page. */
export function SparrowShell({ children, ...props }: ShellProps & { children: ReactNode }) {
  const clients = useOpenClients();
  const right = props.state.settings.sidebarPosition === "right";
  return <ClientsContext value={clients}>
    <div className="flex h-full flex-col">
      <div className={cn("flex min-h-0 flex-1", right && "flex-row-reverse")}>
        <Rail {...props} right={right} />
        <div className={cn("relative flex min-w-0 flex-1 flex-col", props.route.startsWith("/settings/") && unboxed)}>{children}</div>
      </div>
      <StatusBar {...props} />
    </div>
  </ClientsContext>;
}

function RailButton({ label, current = false, right, icon, className, ...props }: { label: string; current?: boolean; right: boolean; icon: ReactNode } & ComponentProps<"button">) {
  return <Tooltip>
    <TooltipTrigger render={<button type="button" aria-label={label} aria-current={current ? "page" : undefined} className={cn(
      "relative grid h-11 w-full shrink-0 place-items-center text-muted-foreground outline-none transition-colors hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset aria-disabled:opacity-50 [&_svg]:size-5 [&_svg]:[stroke-width:1.75]",
      "before:absolute before:inset-y-2 before:w-0.5 before:scale-y-0 before:rounded-full before:bg-foreground before:transition-transform before:duration-300 before:ease-enter aria-[current=page]:text-foreground aria-[current=page]:before:scale-y-100",
      right ? "before:right-0" : "before:left-0", className)} {...props} />}>{icon}</TooltipTrigger>
    <TooltipContent side={right ? "left" : "right"}>{label}</TooltipContent>
  </Tooltip>;
}

function Rail({ route, right, ...props }: ShellProps & { right: boolean }) {
  const { state, navigate } = props;
  const { actions, enableAndOpen, disable, cameFrom } = useWidgetNavigation(props, route);
  const current = route.startsWith("/settings") || route.endsWith("/settings") ? "/settings" : route;
  const page = (target: AppRoute, label: string, icon: ReactNode) => <RailButton label={label} icon={icon} right={right} current={current === target} onClick={() => navigate(target)} />;
  return <nav data-slot="sidebar" aria-label="Main navigation" className={cn("flex w-12 shrink-0 flex-col border-sidebar-border bg-sidebar py-1", right ? "border-l" : "border-r")}>
    {page("/", "Home", <House />)}
    {page("/widgets", "Widgets", <Puzzle />)}
    {state.installedWidgets.length > 0 && <hr className="mx-3 my-1.5 border-sidebar-border" />}
    <div className="flex min-h-0 flex-1 flex-col overflow-y-auto [scrollbar-width:none]">
      {state.installedWidgets.map((widget) => {
        const target: AppRoute = `/widgets/${widget.id}`;
        const enabled = widget.enabled && !state.safeMode;
        return <WidgetContextMenu key={widget.id} actions={actions(widget)}>
          <RailButton right={right} current={current === target} label={enabled ? widget.name : `${widget.name} (disabled)`} className={cn(!enabled && "opacity-50")}
            aria-disabled={state.safeMode || undefined} aria-haspopup={!enabled && !state.safeMode ? "dialog" : undefined}
            icon={widget.logoUrl ? <WidgetLogo trim url={widget.logoUrl} className="size-5 rounded-sm object-contain" /> : <span className="text-sm font-semibold" aria-hidden="true">{[...widget.name][0]?.toUpperCase()}</span>}
            onClick={({ detail }) => {
              if (detail > 1) return;
              cameFrom.current = route;
              if (enabled) navigate(target); else if (!state.safeMode) enableAndOpen(widget);
            }}
            onDoubleClick={() => { if (enabled) disable(widget); }} />
        </WidgetContextMenu>;
      })}
    </div>
    <WidgetSlot name="sidebar.footer" props={{ collapsed: true }} wrap={(children) => <div className="flex flex-col items-center gap-1 py-1">{children}</div>} />
    {page("/settings", "Settings", <SettingsIcon />)}
  </nav>;
}

const statusItem = "flex h-full shrink-0 items-center gap-1.5 px-2.5 whitespace-nowrap [&_svg]:size-3.5";

function StatusButton({ hint, className, ...props }: { hint: string } & ComponentProps<"button">) {
  return <Tooltip>
    <TooltipTrigger render={<button type="button" className={cn(statusItem, "outline-none transition-colors hover:bg-sidebar-accent hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset", className)} {...props} />} />
    <TooltipContent>{hint}</TooltipContent>
  </Tooltip>;
}

const nextTheme: Record<ThemeMode, { mode: ThemeMode; label: string; icon: ReactNode }> = {
  system: { mode: "light", label: "System", icon: <Monitor /> },
  light: { mode: "dark", label: "Light", icon: <Sun /> },
  dark: { mode: "system", label: "Dark", icon: <Moon /> },
};

/** What's true everywhere in the app, on the left, and the window's controls and version on the right. */
function StatusBar({ state, navigate, patchSettings }: ScreenProps) {
  const [clients] = useClients();
  const count = clients?.length;
  const { errors } = useWidgetRegistry();
  const { multiInstance, themeMode } = state.settings;
  const failed = state.widgetErrors.length + errors.size;
  const updates = state.installedWidgets.filter(({ version, availableVersion }) => availableVersion && availableVersion !== version).length;
  const theme = nextTheme[themeMode];
  return <footer aria-label="Status" className="flex h-7 shrink-0 items-center overflow-hidden border-t border-sidebar-border bg-sidebar text-xs text-muted-foreground">
    <StatusButton hint={`Turn multi Roblox ${multiInstance ? "off" : "on"}`} role="switch" aria-checked={multiInstance} aria-label="Multi Roblox" onClick={() => void patchSettings("multiInstance", !multiInstance)}
      className={cn(multiInstance && "bg-brand font-medium text-background hover:bg-brand/90 hover:text-background focus-visible:ring-background")}><AppWindow />Multi Roblox {multiInstance ? "on" : "off"}</StatusButton>
    <span className={statusItem} aria-live="polite">{count !== undefined && `${count} ${count === 1 ? "client" : "clients"} open`}</span>
    {failed > 0 && <StatusButton hint="Show on Widgets" className="text-destructive hover:text-destructive" onClick={() => navigate("/widgets")}><TriangleAlert />{failed} failed to load</StatusButton>}
    {updates > 0 && <StatusButton hint="Show on Widgets" onClick={() => navigate("/widgets")}><CircleArrowUp />{updates} {updates === 1 ? "update" : "updates"}</StatusButton>}
    <span className="flex-1" />
    <StatusButton hint={`Theme: ${theme.label}`} aria-label={`Theme: ${theme.label}`} onClick={() => void patchSettings("themeMode", theme.mode)}>{theme.icon}</StatusButton>
    {!isDemo() && <StatusButton hint="Resize to default aspect ratio" aria-label="Resize to default aspect ratio" onClick={() => void bridge.snapWindow()}><Proportions /></StatusButton>}
    <StatusButton hint="View changelog" onClick={() => navigate("/settings/changelog")}>v{state.version}</StatusButton>
  </footer>;
}
