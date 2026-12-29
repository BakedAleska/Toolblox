import { AppWindow, ChevronRight, ExternalLink, Play, Puzzle, TriangleAlert } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { bridge } from "@/bridge";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import { edition } from "@/edition";
import { lift } from "@/lib/motion";
import { cn } from "@/lib/utils";
import { Panel, Screen, SectionTitle, Spinner, WidgetLogo, confirmCloseAllClients, failure, type ScreenProps } from "@/shared";
import { WidgetSections, WidgetSlot } from "@/widgets/host";
import type { AppState } from "@/types";

/** Milliseconds between client counts. Each count starts a process on Windows. */
const COUNT_INTERVAL = 5_000;

/** The number of open Roblox clients, counted while the window is visible, and a function that
 * counts them now. `undefined` until the first count, and while they can't be counted. */
function useClientCount() {
  const [count, setCount] = useState<number>();
  const newest = useRef(0);
  const refresh = useCallback(async () => {
    const id = ++newest.current;
    const next = await bridge.robloxClientCount().catch(() => undefined);
    if (id === newest.current) setCount(next);
  }, []);
  useEffect(() => {
    const whenVisible = () => { if (document.visibilityState === "visible") void refresh(); };
    whenVisible();
    const timer = window.setInterval(whenVisible, COUNT_INTERVAL);
    document.addEventListener("visibilitychange", whenVisible);
    return () => { newest.current += 1; window.clearInterval(timer); document.removeEventListener("visibilitychange", whenVisible); };
  }, [refresh]);
  return [count, refresh] as const;
}

/** How to run several accounts, which differs because the Roblox website can't open a second client on macOS. */
const severalAccounts: Record<AppState["platform"], string> = {
  windows: "Each client keeps the account it was started with. For each account, open roblox.com in a browser profile signed in to that account and join a game from there.",
  macos: "The Roblox website can't open a second client on macOS. Open Roblox starts each extra client, signed in to the account Roblox remembers.",
};

/** The first page of an app without the account manager: multi Roblox, then widgets. */
export function Home(props: ScreenProps) {
  const { state, navigate, notify, patchSettings } = props;
  const { multiInstance } = state.settings;
  const [count, recount] = useClientCount();
  const [opening, setOpening] = useState(false);
  const open = async () => {
    setOpening(true);
    try { await bridge.openRobloxClient(); }
    catch (error) { notify(failure("Roblox didn't open. Is it installed?", error)); }
    finally { setOpening(false); void recount(); }
  };

  return <Screen title="Home" className="gap-3">
    <Panel className="divide-y rounded-2xl">
      <div className="flex items-center gap-4 p-4">
        <span className={cn("grid size-12 shrink-0 place-items-center rounded-xl bg-muted [&_svg]:size-6", multiInstance ? "text-success" : "text-muted-foreground")} aria-hidden="true"><AppWindow /></span>
        <div className="min-w-0 flex-1">
          <h2 className="text-lg font-semibold tracking-tight">Multi Roblox is {multiInstance ? "on" : "off"}</h2>
          <p id="multi-roblox-state" className="text-sm text-muted-foreground">{multiInstance ? "Several Roblox clients can run at the same time." : "Only one Roblox client can run at a time."}</p>
        </div>
        <Switch checked={multiInstance} onCheckedChange={(value) => void patchSettings("multiInstance", value)} aria-label="Multi Roblox" aria-describedby="multi-roblox-state" />
      </div>
      <div className="flex flex-wrap items-center gap-2 px-4 py-3">
        <p className="mr-auto flex items-baseline gap-2 text-sm" aria-live="polite">
          <span className="text-2xl leading-none font-semibold tabular-nums">{count ?? "–"}</span>
          <span className="text-muted-foreground">{count === undefined ? "Roblox clients" : count === 1 ? "Roblox client open" : "Roblox clients open"}</span>
        </p>
        <Button variant="outline" size="lg" disabled={count === 0} onClick={() => confirmCloseAllClients(props, () => void recount())}>Close all clients</Button>
        <Button size="lg" className="px-4" disabled={opening} onClick={() => void open()}>{opening ? <Spinner /> : <Play />}Open Roblox</Button>
      </div>
      <div className="space-y-1 px-4 py-3">
        <h3 className="text-sm font-medium">Several accounts</h3>
        <p className="max-w-3xl text-xs text-pretty text-muted-foreground">{severalAccounts[state.platform]}</p>
      </div>
    </Panel>

    <WidgetSlot name="dashboard.stats" props={{}} wrap={(children) => <div className="grid grid-cols-[repeat(auto-fit,minmax(120px,1fr))] gap-list">{children}</div>} />

    <section aria-label="Widgets" className="flex flex-col gap-1">
      <SectionTitle action={<span className="-mr-2.5 flex items-center">
        {state.widgetErrors.length > 0 && <Button variant="ghost" size="sm" className="text-destructive" onClick={() => navigate("/widgets")}><TriangleAlert />{state.widgetErrors.length} failed to load</Button>}
        <Button variant="ghost" size="sm" className="text-muted-foreground" onClick={() => navigate("/widgets")}>Browse widgets<ChevronRight data-icon="inline-end" aria-hidden="true" /></Button>
      </span>}>Widgets</SectionTitle>
      {state.installedWidgets.length ? <div className="grid grid-cols-[repeat(auto-fill,minmax(180px,1fr))] gap-list">
        {state.installedWidgets.map((widget) => {
          const usable = widget.enabled && !state.safeMode;
          const update = widget.availableVersion && widget.availableVersion !== widget.version;
          return <button key={widget.id} type="button" onClick={() => navigate(usable ? `/widgets/${widget.id}` : "/widgets")}
            className={cn("flex h-14 min-w-0 items-center gap-3 rounded-xl bg-card px-3 text-left ring-1 ring-foreground/8 outline-none focus-visible:ring-2 focus-visible:ring-ring", lift)}>
            <span className={cn("grid size-9 shrink-0 place-items-center overflow-hidden rounded-lg bg-muted text-muted-foreground", !usable && "opacity-50")} aria-hidden="true">
              {widget.logoUrl ? <WidgetLogo url={widget.logoUrl} className="size-full object-cover" /> : <Puzzle className="size-4" />}
            </span>
            <span className="min-w-0">
              <span className="block truncate text-sm font-medium">{widget.name}</span>
              <span className="block truncate text-xs text-muted-foreground">{!usable ? "Disabled" : update ? "Update available" : widget.version ? `v${widget.version}` : "Enabled"}</span>
            </span>
          </button>;
        })}
      </div>
        : <div className="flex flex-wrap items-center justify-center gap-x-4 gap-y-2 rounded-xl border border-dashed px-4 py-3">
          <p className="text-sm font-medium">No widgets installed</p>
          <Button variant="outline" size="sm" onClick={() => navigate("/widgets")}><Puzzle />Browse widgets</Button>
        </div>}
    </section>

    <WidgetSections state={state} />

    <p className="mt-auto flex flex-wrap items-center gap-x-1 pt-2 text-xs text-muted-foreground">
      {edition.name} has no account manager. Toolblox is the app that manages accounts.
      <Button variant="link" size="sm" className="h-auto px-0 text-xs" onClick={() => void bridge.openExternal("https://toolblox.dev")}>View Toolblox<ExternalLink /></Button>
    </p>
  </Screen>;
}
