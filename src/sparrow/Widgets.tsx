import { MoreHorizontal, Puzzle, RefreshCw } from "lucide-react";
import { useId, useState, type ReactNode } from "react";
import { Button } from "@/components/ui/button";
import { DropdownMenu, DropdownMenuContent, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { edition } from "@/edition";
import { cn } from "@/lib/utils";
import { WidgetContextMenu, WidgetMenuItems, useWidgetLibrary } from "@/screens/WidgetMenu";
import { Requirement, access } from "@/screens/Widgets";
import { SectionTitle, Spinner, WidgetLogo, type ScreenProps } from "@/shared";
import { SparrowScreen, column } from "@/sparrow/Screen";
import { useWidgetRegistry } from "@/widgets/host";
import type { WidgetSummary } from "@/types";

/** Installed widgets, then the catalogue, as one list. Selecting a row shows its full description, version, and permissions. */
export function SparrowWidgets(props: ScreenProps) {
  const { state, navigate } = props;
  const { errors } = useWidgetRegistry();
  const { working, actions, install, toggle, update, retryCatalogue } = useWidgetLibrary(props);

  /** The one thing to do with an installed widget now: enable it, update it, or open it. */
  const next = (widget: WidgetSummary) => {
    const busy = working.has(widget.id);
    if (!widget.enabled) return <Button variant="ghost" size="sm" disabled={busy} aria-label={`Enable ${widget.name}`} onClick={() => toggle(widget, true)}>{busy && <Spinner />}Enable</Button>;
    if (hasUpdate(widget) && !widget.availableNeedsApp) return <Button size="sm" disabled={busy} aria-label={`Update ${widget.name} to v${widget.availableVersion}`} onClick={() => update(widget)}>{busy && <Spinner />}Update</Button>;
    return <Button variant="ghost" size="sm" disabled={busy || state.safeMode} aria-label={`Open ${widget.name}`} onClick={() => navigate(`/widgets/${widget.id}`)}>Open</Button>;
  };

  return <SparrowScreen title="Widgets" className={column}>
    {state.widgetErrors.length > 0 && <div className="space-y-1 text-sm text-destructive">{state.widgetErrors.map((error) => <p key={error}>{error}</p>)}</div>}

    {state.installedWidgets.length > 0 && <section aria-label="Installed">
      <SectionTitle>Installed</SectionTitle>
      <ul>{state.installedWidgets.map((widget) => <WidgetContextMenu key={widget.id} actions={actions(widget)}>
        <WidgetRow {...widget} dimmed={!widget.enabled} action={<>
          {next(widget)}
          <DropdownMenu>
            <DropdownMenuTrigger render={<Button variant="ghost" size="icon-sm" className="text-muted-foreground" aria-label={`More actions for ${widget.name}`} />}><MoreHorizontal /></DropdownMenuTrigger>
            <DropdownMenuContent align="end" className="min-w-40"><WidgetMenuItems actions={actions(widget)} /></DropdownMenuContent>
          </DropdownMenu>
        </>}>
          {errors.has(widget.id) && <p className="text-destructive">Failed to load. {errors.get(widget.id)}</p>}
          {hasUpdate(widget) && widget.availableNeedsApp && <p className="text-warning">v{widget.availableVersion} requires {edition.name} {widget.availableNeedsApp} or later.</p>}
        </WidgetRow>
      </WidgetContextMenu>)}</ul>
    </section>}

    <section aria-label="Catalogue" className="not-first-of-type:mt-6">
      <SectionTitle>Catalogue</SectionTitle>
      {state.catalogueError ? <div className="flex items-center gap-4 py-2">
        <p className="flex-1 text-sm text-destructive">The catalogue couldn't be loaded. Is the connection working? ({state.catalogueError})</p>
        <Button variant="outline" size="sm" disabled={working.has("catalogue")} onClick={retryCatalogue}>{working.has("catalogue") ? <Spinner /> : <RefreshCw />}Retry</Button>
      </div>
        : state.catalogue.length ? <ul>{state.catalogue.map((entry) => <WidgetRow key={entry.id} {...entry}
          details={entry.minAppVersion && entry.supported && <Requirement version={entry.minAppVersion} supported />}
          action={<Button variant="outline" size="sm" disabled={working.has(entry.id) || !entry.supported} aria-label={`Install ${entry.name}`} onClick={() => install(entry)}>{working.has(entry.id) && <Spinner />}Install</Button>}>
          {entry.minAppVersion && !entry.supported && <Requirement version={entry.minAppVersion} supported={false} />}
        </WidgetRow>)}</ul>
        : <p className="py-2 text-sm text-muted-foreground">No widgets available.</p>}
    </section>
  </SparrowScreen>;
}

const hasUpdate = ({ version, availableVersion }: WidgetSummary) => !!availableVersion && availableVersion !== version;

/** A widget's icon, or a puzzle piece when it has none. */
export function RowLogo({ url, dimmed = false }: { url?: string; dimmed?: boolean }) {
  const [failed, setFailed] = useState(false);
  return <span className={cn("grid size-9 shrink-0 place-items-center text-muted-foreground", dimmed && "opacity-50")} aria-hidden="true">
    {url && !failed ? <WidgetLogo url={url} className="size-full rounded-lg object-cover" onError={() => setFailed(true)} /> : <Puzzle className="size-6 [stroke-width:1.5]" />}
  </span>;
}

/** One widget. `children` are warnings, which always show. `details` show once the row is selected. */
function WidgetRow({ name, logoUrl, version, description, permissions, dimmed = false, action, details, children }: { name: string; logoUrl?: string; version?: string; description: string; permissions: string[]; dimmed?: boolean; action: ReactNode; details?: ReactNode; children?: ReactNode }) {
  const id = useId();
  const [open, setOpen] = useState(false);
  return <li className="group/row relative -mx-3 flex items-start gap-3 rounded-lg px-3 py-2.5 transition-colors hover:bg-muted/50">
    <RowLogo url={logoUrl} dimmed={dimmed} />
    <div className="min-w-0 flex-1 text-xs">
      <button type="button" aria-expanded={open} aria-controls={id} onClick={() => setOpen(!open)}
        className="block max-w-full truncate text-left text-sm font-medium outline-none after:absolute after:inset-0 after:rounded-lg focus-visible:after:ring-2 focus-visible:after:ring-ring focus-visible:after:ring-inset">{name}{dimmed && <span className="ml-2 text-xs font-normal text-muted-foreground">Disabled</span>}</button>
      <p className={cn("text-sm text-muted-foreground", open ? "whitespace-pre-line" : "truncate")}>{description || "No description."}</p>
      <div id={id} hidden={!open} className="mt-2 space-y-0.5 text-muted-foreground">
        {version && <p>Version {version}</p>}
        <p>{access(permissions)}</p>
        {details}
      </div>
      {children}
    </div>
    <div className="relative z-1 flex shrink-0 items-center gap-1 self-start py-1">{action}</div>
  </li>;
}
