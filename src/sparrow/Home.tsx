import { AppWindow, ChevronRight, Play, X } from "lucide-react";
import { useState, type ReactNode } from "react";
import { bridge } from "@/bridge";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import { cn } from "@/lib/utils";
import { useWidgetLibrary } from "@/screens/WidgetMenu";
import { IconButton, SectionTitle, Spinner, confirmCloseAllClients, failure, type ScreenProps } from "@/shared";
import { SparrowScreen } from "@/sparrow/Screen";
import { useClients } from "@/sparrow/Shell";
import { RowLogo } from "@/sparrow/Widgets";
import { WidgetSections, WidgetSlot } from "@/widgets/host";
import type { AppState, RobloxClient } from "@/types";

/** How to run several accounts, which differs because the Roblox website can't open a second client on macOS. */
const severalAccounts: Record<AppState["platform"], string> = {
  windows: "Each client keeps the account it was started with. For each account, open roblox.com in a browser profile signed in to that account and join a game from there.",
  macos: "The Roblox website can't open a second client on macOS. Open Roblox starts each extra client, signed in to the account Roblox remembers.",
};

/** The most widgets Home lists. The Widgets page has the rest. */
const WIDGETS_SHOWN = 6;

const openFor = (seconds: number) => seconds < 60 ? "Just opened" : `Open for ${seconds >= 3600 ? `${Math.floor(seconds / 3600)}h ` : ""}${Math.floor(seconds % 3600 / 60)}m`;

/** Sparrow's first page: multi Roblox, then the open clients beside the widgets. */
export function SparrowHome(props: ScreenProps) {
  const { state, notify, patchSettings } = props;
  const { multiInstance } = state.settings;
  const [, refresh] = useClients();
  const [opening, setOpening] = useState(false);
  const open = async () => {
    setOpening(true);
    try { await bridge.openRobloxClient(); }
    catch (error) { notify(failure("Roblox didn't open. Is it installed?", error)); }
    finally { setOpening(false); void refresh(); }
  };

  return <SparrowScreen className="max-w-6xl gap-6 pt-6">
    <section className="flex flex-wrap items-center gap-x-4 gap-y-3">
      <h1 className="text-2xl font-semibold tracking-tight">Multi Roblox is {multiInstance ? "on" : "off"}</h1>
      <Switch className="mt-0.5 scale-125 data-checked:bg-brand" checked={multiInstance} onCheckedChange={(value) => void patchSettings("multiInstance", value)} aria-label="Multi Roblox" />
      <Button size="lg" className="ml-auto px-4" disabled={opening} onClick={() => void open()}>{opening ? <Spinner /> : <Play />}Open Roblox</Button>
    </section>
    <div className="grid flex-1 grid-cols-1 content-start gap-x-8 gap-y-6 border-t pt-4 @2xl:grid-cols-2 @2xl:content-stretch">
      <Clients {...props} />
      <HomeWidgets {...props} />
    </div>
    <WidgetSlot name="dashboard.stats" props={{}} wrap={(children) => <div className="grid grid-cols-[repeat(auto-fit,minmax(120px,1fr))] gap-list">{children}</div>} />
    <WidgetSections state={state} />
  </SparrowScreen>;
}

function Row({ icon, title, detail, action, className }: { icon: ReactNode; title: string; detail?: string; action: ReactNode; className?: string }) {
  return <li className={cn("-mx-2 flex items-center gap-3 rounded-lg px-2 py-2 transition-colors hover:bg-muted/50", className)}>
    {icon}
    <div className="min-w-0 flex-1">
      <p className="truncate text-sm font-medium">{title}</p>
      {detail && <p className="truncate text-xs text-muted-foreground">{detail}</p>}
    </div>
    <div className="flex shrink-0 items-center gap-1">{action}</div>
  </li>;
}

function Clients(props: ScreenProps) {
  const { state, notify, confirm } = props;
  const [clients, refresh] = useClients();
  const show = (client: RobloxClient) => bridge.showClient(client.pid).catch((error) => { notify(failure("The client couldn't be shown. Is it still open?", error)); void refresh(); });
  const close = (client: RobloxClient, name: string) => confirm({
    title: `Close ${name}?`, message: "Unsaved progress in this Roblox client is lost.", action: "Close", danger: true,
    run: async () => {
      try { await bridge.closeClient(client.pid); }
      catch (error) { notify(failure(`${name} couldn't be closed. Does retrying help?`, error)); }
      finally { void refresh(); }
    },
  });
  return <section aria-label="Clients">
    <SectionTitle action={!!clients?.length && <Button variant="ghost" size="sm" className="-mr-2 text-muted-foreground" onClick={() => confirmCloseAllClients(props, () => void refresh())}>Close all</Button>}>Clients</SectionTitle>
    {clients?.length === 0 && <p className="mt-1 rounded-xl border border-dashed px-3 py-5 text-center text-sm text-muted-foreground">No clients open.</p>}
    {!!clients?.length && <ul className="mt-1 grid gap-2">{clients.map((client, index) => {
      const name = `Client ${index + 1}`;
      return <Row key={client.pid} className="mx-0 rounded-xl bg-brand/10 p-3 ring-1 ring-brand/25 ring-inset hover:bg-brand/15" title={name} detail={client.openSeconds === null ? undefined : openFor(client.openSeconds)}
        icon={<span className="grid size-9 shrink-0 place-items-center rounded-lg bg-brand text-background" aria-hidden="true"><AppWindow className="size-5" /></span>}
        action={<>
          {state.platform === "windows" && <Button variant="ghost" size="sm" aria-label={`Show ${name}`} onClick={() => void show(client)}>Show</Button>}
          <IconButton label={`Close ${name}`} size="icon-sm" className="text-muted-foreground" onClick={() => close(client, name)}><X /></IconButton>
        </>} />;
    })}</ul>}
    <details open={clients?.length === 0} className="group/accounts mt-3 text-sm text-muted-foreground">
      <summary className="-ml-1 inline-flex cursor-pointer list-none items-center gap-1 rounded-sm px-1 py-0.5 outline-none transition-colors hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring [&::-webkit-details-marker]:hidden">
        <ChevronRight className="size-4 transition-transform group-open/accounts:rotate-90" aria-hidden="true" />Using several accounts
      </summary>
      <p className="mt-2 pl-4 text-pretty">{severalAccounts[state.platform]}</p>
    </details>
  </section>;
}

/** Enabled widgets, then widgets to install. */
function HomeWidgets(props: ScreenProps) {
  const { state, navigate } = props;
  const { working, install } = useWidgetLibrary(props);
  const enabled = state.safeMode ? [] : state.installedWidgets.filter((widget) => widget.enabled).slice(0, WIDGETS_SHOWN);
  const available = state.catalogue.filter(({ id, supported }) => supported && !state.installedWidgets.some((widget) => widget.id === id)).slice(0, WIDGETS_SHOWN - enabled.length);
  return <section aria-label="Widgets" className="@2xl:border-l @2xl:pl-8">
    <SectionTitle action={<Button variant="ghost" size="sm" className="-mr-2 text-muted-foreground" onClick={() => navigate("/widgets")}>View all</Button>}>Widgets</SectionTitle>
    <ul>
      {enabled.map((widget) => <Row key={widget.id} icon={<RowLogo url={widget.logoUrl} />} title={widget.name} detail={widget.description}
        action={<Button variant="ghost" size="sm" aria-label={`Open ${widget.name}`} onClick={() => navigate(`/widgets/${widget.id}`)}>Open</Button>} />)}
      {available.map((entry) => <Row key={entry.id} icon={<RowLogo url={entry.logoUrl} />} title={entry.name} detail={entry.description}
        action={<Button variant="outline" size="sm" disabled={working.has(entry.id)} aria-label={`Install ${entry.name}`} onClick={() => install(entry)}>{working.has(entry.id) && <Spinner />}Install</Button>} />)}
    </ul>
    {!enabled.length && !available.length && <p className="py-2 text-sm text-muted-foreground">No widgets available.</p>}
  </section>;
}
