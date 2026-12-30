import { ArrowDown, FolderInput, FolderPlus, ArrowUp, Copy, Folders, Gamepad2, KeyRound, GripVertical, LayoutList, ListChecks, Pencil, MapPin, MapPinOff, MoreHorizontal, Play, Plus, Search, Star, StickyNote, Tag, Trash2, UserRound, Users, X } from "lucide-react";
import { Fragment, useEffect, useMemo, useRef, useState, type KeyboardEvent as ReactKeyboardEvent, type MouseEvent, type PointerEvent, type ReactNode } from "react";
import { Badge, badgeVariants } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { DropdownMenu, DropdownMenuCheckboxItem, DropdownMenuContent, DropdownMenuItem, DropdownMenuSeparator, DropdownMenuSub, DropdownMenuSubContent, DropdownMenuSubTrigger, DropdownMenuTrigger } from "@/components/ui/dropdown-menu";
import { Input } from "@/components/ui/input";
import { bridge } from "@/bridge";
import { cn } from "@/lib/utils";
import { accountName, currentGame, inGame, isNote, listEntries, matchAccount, noteFor, relativeTime, setTagMember, sortAccounts, tagMembers, targetUserId } from "@/logic";
import { AccountCard, EmptyState, Hint, IconButton, Panel, Screen, Spinner, PresenceMark, placeLabel, presenceLabel, presenceShort, type ScreenProps, failure } from "@/shared";
import type { Account } from "@/types";
import { WidgetSlot } from "@/widgets/host";
import { searchDestinationFor, searchGroupDestinationFor } from "@/screens/PlaceSearch";
import { GroupCard, editGroup, matchGroup } from "@/screens/Groups";
import { NoteCard } from "@/screens/Notes";
import type { AccountGroup, AccountTag, Note, TagColor } from "@/types";

/** Fades a row control in while the row is hovered or focused. Touch screens always show it. */
const reveal = "opacity-0 transition-opacity duration-200 motion-reduce:transition-none group-hover:opacity-100 group-has-focus-visible:opacity-100 group-has-data-popup-open:opacity-100 pointer-coarse:opacity-100";

/** Each tag color's swatch class, from the theme's `--tag-*` tokens. */
const tagColors: Record<TagColor, string> = { gray: "bg-tag-gray", red: "bg-tag-red", orange: "bg-tag-orange", yellow: "bg-tag-yellow", green: "bg-tag-green", blue: "bg-tag-blue" };

/** What the list shows, in the order the view button goes through. Notes show in every view. */
const views = [
  { id: "all", label: "All", icon: <LayoutList />, empty: "No accounts", account: () => true, groups: true },
  { id: "pinned", label: "Pinned accounts", short: "Pinned", icon: <Star />, empty: "No pinned accounts", account: (account: Account) => !!account.pinned, groups: false },
  { id: "playing", label: "In game", icon: <Gamepad2 />, empty: "No accounts in game", account: (account: Account) => account.presence === "playing" && !account.inStudio, groups: false },
  { id: "groups", label: "Groups", icon: <Folders />, empty: "No groups", account: () => false, groups: true },
];
const viewKey = "toolblox-accounts-view";
const savedView = () => { try { return Math.max(0, views.findIndex(({ id }) => id === localStorage.getItem(viewKey))); } catch { return 0; } };

/** Set before navigating to Accounts to open the first account's menu, where pinning lives. */
let openFirstMenu = false;
export const showAccountMenu = () => { openFirstMenu = true; };

export function Accounts({ state, refresh, navigate, notify, done, confirm, join, joining, joinProgress, cancelJoin, signIn, patchSettings }: ScreenProps) {
  /** The destination bar's text. */
  const destination = state.settings.placeId ? { verb: targetUserId(state.settings.placeId) === undefined ? "Joins" : "Follows", name: placeLabel(state, state.settings.placeId) } : undefined;
  const { settings } = state;
  const [search, setSearch] = useState("");
  useEffect(() => {
    const open = (event: KeyboardEvent) => { if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "f") { event.preventDefault(); document.querySelector<HTMLInputElement>("input[name=search]")?.focus(); } };
    window.addEventListener("keydown", open);
    return () => window.removeEventListener("keydown", open);
  }, []);
  const [selected, setSelected] = useState<Set<number>>(new Set());
  const [viewIndex, setViewIndex] = useState(savedView);
  const view = views[viewIndex];
  const nextView = views[(viewIndex + 1) % views.length];
  /** Whether the view button shows its view's name, which it does briefly after a change. */
  const [viewNamed, setViewNamed] = useState(false);
  const viewTimer = useRef<number>(undefined);
  useEffect(() => () => window.clearTimeout(viewTimer.current), []);
  /** Changing the view clears the selection, so a join never includes accounts that aren't shown. */
  const showView = (next: typeof view) => {
    if (next !== view) {
      window.clearTimeout(viewTimer.current);
      setViewNamed(true);
      viewTimer.current = window.setTimeout(() => setViewNamed(false), 1500);
    }
    setSelected(new Set());
    setViewIndex(views.indexOf(next));
    try { localStorage.setItem(viewKey, next.id); } catch { /* The view goes back to all accounts next time. */ }
  };
  const [adding, setAdding] = useState(false);
  const [dragged, setDragged] = useState<number>();
  const [over, setOver] = useState<number>();
  const [menuFor, setMenuFor] = useState<number>();
  /** The row whose actions are rendered: the open one, kept briefly after closing so it slides shut. */
  const [actionsFor, setActionsFor] = useState<number>();
  useEffect(() => {
    if (menuFor !== undefined) { setActionsFor(menuFor); return; }
    const timer = window.setTimeout(() => setActionsFor(undefined), 200);
    return () => window.clearTimeout(timer);
  }, [menuFor]);
  /** Pin changes show at once and are saved in the background. Each is dropped once saved. */
  const [pinOverrides, setPinOverrides] = useState<Record<number, boolean>>({});
  /** The game's notes, then its accounts: pinned ones first in each, then the rest, in the chosen order. */
  const sorted = useMemo(() => {
    const entries = listEntries(state.accounts, settings).map((account) => account.id in pinOverrides ? { ...account, pinned: pinOverrides[account.id] } : account);
    const rank = (entry: Account) => (isNote(entry) ? 0 : 2) + (entry.pinned ? 0 : 1);
    return sortAccounts(entries, settings.sortOrder).sort((a, b) => rank(a) - rank(b));
  }, [state.accounts, settings, pinOverrides]);
  const query = search.trim();
  useEffect(() => { if (openFirstMenu) { openFirstMenu = false; showView(views[0]); setMenuFor(sorted.find((entry) => !isNote(entry))?.id); } }, []);
  /** Open row actions close on Escape or a press outside them. */
  useEffect(() => {
    if (menuFor === undefined) return;
    const outside = (event: globalThis.PointerEvent) => { if (!(event.target as Element).closest?.(`[data-account-actions="${menuFor}"], [data-actions-toggle="${menuFor}"], [role=menu], [role=dialog], [role=alertdialog]`)) setMenuFor(undefined); };
    const escape = (event: KeyboardEvent) => { if (event.key === "Escape") setMenuFor(undefined); };
    document.addEventListener("pointerdown", outside, true);
    document.addEventListener("keydown", escape);
    return () => { document.removeEventListener("pointerdown", outside, true); document.removeEventListener("keydown", escape); };
  }, [menuFor]);
  const tags = settings.tags ?? [];
  /** Everything arranged here belongs to the default destination's game, when it is one. */
  const game = currentGame(settings.placeId);
  const notes = settings.notes;
  const noteOf = (id: number) => notes.find((note) => note.id === id);
  const saveNote = (note: Note) => patchSettings("notes", notes.some(({ id }) => id === note.id) ? notes.map((current) => current.id === note.id ? note : current) : [...notes, note]);
  /** Whether an empty note is open under the pinned notes. It's saved once it has text. */
  const [drafting, setDrafting] = useState(false);
  /** A note that was just added. The notes scroll to it when the sort order puts it out of view. */
  const addedNote = useRef<number>(undefined);
  useEffect(() => {
    if (addedNote.current === undefined) return;
    document.querySelector(`[data-account-id="${addedNote.current}"]`)?.scrollIntoView({ block: "nearest" });
    addedNote.current = undefined;
  }, [notes]);
  /** The saved note being edited. */
  const [editing, setEditing] = useState<number>();
  const editNote = (id: number, name: string, text: string) => {
    setEditing(undefined);
    const note = noteOf(id);
    if (note && text && (text !== note.text || name !== (note.name ?? ""))) void saveNote({ ...note, name, text });
  };
  const addNote = (name: string, text: string) => {
    setDrafting(false);
    if (!text) return;
    addedNote.current = -Date.now();
    void saveNote({ id: addedNote.current, game, name, text, pinned: false, tagIds: [], addedAt: Math.floor(Date.now() / 1000) });
  };
  const tagsOf = (account: Account) => tags.filter((tag) => isNote(account) ? noteOf(account.id)?.tagIds.includes(tag.id) : tagMembers(tag, game).includes(account.id));
  const setTag = (account: Account, tag: AccountTag, on: boolean) => {
    if (!isNote(account)) { void saveTag(setTagMember(tag, account.id, on, game)); return; }
    const note = noteOf(account.id);
    if (!note) return;
    if (!tags.some(({ id }) => id === tag.id)) void saveTag(tag);
    void saveNote({ ...note, tagIds: [...note.tagIds.filter((id) => id !== tag.id), ...on ? [tag.id] : []] });
  };
  const saveTag = (tag: AccountTag) => patchSettings("tags", tags.some(({ id }) => id === tag.id) ? tags.map((current) => current.id === tag.id ? tag : current) : [...tags, tag]);
  const deleteTag = (tag: AccountTag) => confirm({ title: `Delete ${tag.name}?`, message: "Any accounts and notes using this tag will have it removed, in every game.", action: "Delete", danger: true,
    run: async () => { if (await patchSettings("tags", tags.filter(({ id }) => id !== tag.id))) done(`Deleted ${tag.name}.`); } });
  const tagLine = (account: Account) => tagsOf(account).map((tag) => <TagChip key={tag.id} tag={tag} save={saveTag} remove={() => setTag(account, tag, false)} />);
  const inView = sorted.filter((entry) => isNote(entry) || view.account(entry));
  const visible = query ? inView.filter((account) => matchAccount(isNote(account) ? account : { ...account, notes: noteFor(account, game) }, query, tagsOf(account).map(({ name }) => name).join(" "))) : inView;
  const visibleNotes = visible.filter(isNote);
  const visibleAccounts = visible.filter((entry) => !isNote(entry));
  const reorderable = settings.sortOrder === "manual" && !query && view.id !== "playing";

  /** Selection starts from the header button or a double-click, and stays on until stopped. */
  const [selectMode, setSelectMode] = useState(false);
  const selecting = selectMode || selected.size > 0;
  /** Selected accounts whose join is in progress, which the selection bar can cancel together. */
  const joiningSelected = [...selected].filter((id) => joining.includes(id));
  const stopSelecting = () => { setSelected(new Set()); setSelectMode(false); };
  const groups = settings.groups ?? [];
  const gameGroups = inGame(groups, game);
  const shownGroups = gameGroups.filter((group) => view.groups && (!query || matchGroup(state, group, query)));
  const openGroup = (group: AccountGroup) => { editGroup(group); navigate("/accounts/group"); };
  const newGroup = (accountIds: number[]) => { if (!view.groups) showView(views[0]); openGroup({ id: crypto.randomUUID(), game, name: "", accountIds, pinned: false, notes: "" }); };
  const saveGroup = (group: AccountGroup) => {
    const exists = groups.some(({ id }) => id === group.id);
    void patchSettings("groups", exists ? groups.map((current) => current.id === group.id ? group : current) : [...groups, group]);
  };
  /** Pinned groups sit with pinned accounts. Other groups come last, under their own heading. */
  const pinnedGroups = shownGroups.filter(({ pinned }) => pinned);
  const otherGroups = shownGroups.filter(({ pinned }) => !pinned);
  /** Pinned accounts get their own heading when both groups are shown. */
  const grouped = (pinnedGroups.length > 0 || visibleAccounts.some(({ pinned }) => pinned)) && (visibleAccounts.some(({ pinned }) => !pinned) || otherGroups.length > 0);
  const groupCard = (group: AccountGroup) => <GroupCard key={group.id} state={state} join={join} joining={joining} cancelJoin={cancelJoin} group={group}
          className={settings.compactMode ? "py-2" : undefined} patchGroup={saveGroup}
          edit={() => openGroup(group)}
          selectMembers={() => { showView(views[0]); setSelected(new Set(group.accountIds.filter((id) => state.accounts.some((account) => account.id === id)))); setSelectMode(true); }}
          setDestination={() => { searchGroupDestinationFor(group.id); navigate("/accounts/places"); }}
          remove={() => confirm({ title: `Delete ${group.name}?`, message: "Deletes the group. Its accounts stay on this device.", action: "Delete", danger: true,
            run: async () => { if (await patchSettings("groups", groups.filter(({ id }) => id !== group.id))) done(`Deleted ${group.name}.`); } })} />;
  const toggleSelection = (id: number) => setSelected((current) => { const next = new Set(current); if (next.has(id)) next.delete(id); else next.add(id); return next; });
  /** Double-clicking a row starts a selection, and once one exists a click toggles a row. Clicks on the row's own controls don't count. */
  const rowClick = (event: MouseEvent<HTMLElement>, id: number) => {
    if ((event.target as HTMLElement).closest("button, a, input, textarea, [role=checkbox], [role=menuitem]")) return;
    if (event.type === "dblclick" ? selecting : !selecting) return;
    window.getSelection()?.removeAllRanges();
    toggleSelection(id);
  };
  const addAccount = async () => { setAdding(true); try { const account = await bridge.beginRobloxLogin(); done(`Added ${accountName(account)}.`); showView(views[0]); await refresh(); } catch (error) { notify(failure(`Sign-in didn't complete. Was the sign-in window closed?`, error)); } finally { setAdding(false); } };
  const persistOrder = (next: Account[]) => patchSettings("accountOrders", { ...settings.accountOrders, [game ?? ""]: next.map(({ id }) => id) });
  const move = (id: number, direction: -1 | 1) => { const index = sorted.findIndex((account) => account.id === id); const target = index + direction; if (index < 0 || !sorted[target] || isNote(sorted[target]) !== isNote({ id })) return; const next = [...sorted];[next[index], next[target]] = [next[target], next[index]]; void persistOrder(next); };
  const drop = (targetId?: number) => { setDragged(undefined); setOver(undefined); if (dragged === undefined || targetId === undefined || dragged === targetId) return; const next = [...sorted]; const from = next.findIndex(({ id }) => id === dragged); const to = next.findIndex(({ id }) => id === targetId); next.splice(to, 0, next.splice(from, 1)[0]); void persistOrder(next); };
  /** The row under the pointer that the dragged one can take the place of. Notes and accounts don't mix. */
  const rowAt = (event: PointerEvent<Element>) => { const id = (document.elementFromPoint(event.clientX, event.clientY)?.closest("[data-account-id]") as HTMLElement | null)?.dataset.accountId; return id && Number(id) < 0 === Number(dragged) < 0 ? Number(id) : undefined; };
  const setPinned = (account: Account, pinned: boolean) => {
    const note = noteOf(account.id);
    if (note) return saveNote({ ...note, pinned }).then((saved) => { if (saved) done(`${pinned ? "Pinned" : "Unpinned"} the note ${pinned ? "to" : "from"} the dashboard.`); });
    setPinOverrides((current) => ({ ...current, [account.id]: pinned }));
    const settle = () => setPinOverrides(({ [account.id]: _, ...rest }) => rest);
    return bridge.setAccountPinned(account.id, pinned, game).then(() => { done(`${pinned ? "Pinned" : "Unpinned"} ${accountName(account)} ${pinned ? "to" : "from"} the dashboard.`); return refresh(); }).finally(settle).catch((error) => notify(failure(`The account wasn't ${pinned ? "pinned" : "unpinned"}. Does retrying help?`, error)));
  };
  const setAccountPlace = (account: Account, placeId: string | null) => bridge.setAccountPlace(account.id, placeId, game).then(() => { done(`${accountName(account)} uses the default destination.`); return refresh(); }).catch((error) => notify(failure(`The place wasn't saved. Does retrying help?`, error)));

  const dragHandle = (id: number) => reorderable && <GripVertical className="size-4 shrink-0 cursor-grab touch-none text-muted-foreground/50 group-hover:text-muted-foreground active:cursor-grabbing" aria-hidden="true"
    onPointerDown={(event) => { event.preventDefault(); event.currentTarget.setPointerCapture(event.pointerId); setDragged(id); }}
    onPointerMove={(event) => { if (dragged !== undefined) setOver(rowAt(event)); }}
    onPointerUp={(event) => drop(rowAt(event))} onPointerCancel={() => drop()} />;
  const moveButtons = (id: number, index: number, count: number) => reorderable && <>
    <IconButton label="Move up" size="icon-sm" className="text-muted-foreground" disabled={index === 0} onClick={() => move(id, -1)}><ArrowUp /></IconButton>
    <IconButton label="Move down" size="icon-sm" className="text-muted-foreground" disabled={index === count - 1} onClick={() => move(id, 1)}><ArrowDown /></IconButton>
  </>;
  /** A row's actions, which slide open from its More button. */
  const rowActions = (account: Account, children: ReactNode) => {
    const open = menuFor === account.id;
    return <>
      <span data-account-actions={account.id} inert={!open} className={cn("grid transition-[grid-template-columns,opacity] duration-200 ease-out motion-reduce:transition-none", open ? "grid-cols-[1fr] opacity-100" : "grid-cols-[0fr] opacity-0")}>
        <span className="flex min-w-0 items-center gap-1 overflow-hidden" role="group" aria-label={`Actions for ${accountName(account)}`}>{(open || actionsFor === account.id) && children}</span>
      </span>
      <IconButton label={open ? "Hide actions" : `More actions for ${accountName(account)}`} size="icon-sm" aria-expanded={open} data-actions-toggle={account.id}
        className={cn("text-muted-foreground", open ? "opacity-100" : !isNote(account) && reveal)} onClick={() => setMenuFor(open ? undefined : account.id)}>
        {open ? <X /> : <MoreHorizontal />}
      </IconButton>
    </>;
  };
  const pinButton = (account: Account) => <IconButton label={account.pinned ? "Unpin from dashboard" : "Pin to dashboard"} size="icon-sm" aria-pressed={account.pinned}
    className={cn("text-muted-foreground", !account.pinned && !isNote(account) && reveal)} onClick={() => void setPinned(account, !account.pinned)}>
    <Star className={cn(account.pinned && "fill-current")} />
  </IconButton>;

  const firstUnpinned = visibleAccounts.findIndex(({ pinned }) => !pinned);
  const copyNote = (note: Account) => void navigator.clipboard.writeText(note.notes).then(() => done("Note copied."), (error) => notify(failure(`The note wasn't copied. Does retrying help?`, error)));
  const noteCard = (note: Account, index: number) => <NoteCard key={note.id} data-account-id={note.id} name={note.displayName} text={note.notes} showMark={settings.showAvatars} markClassName="size-8"
    className={cn("group py-2 transition-opacity", dragged === note.id && "opacity-50", over === note.id && dragged !== note.id && "ring-2 ring-ring")}
    leading={dragHandle(note.id)}
    copy={() => copyNote(note)}
    save={editing === note.id ? (name, text) => editNote(note.id, name, text) : undefined} cancel={() => setEditing(undefined)}
    inline={tagsOf(note).length > 0 && <div className="mt-1 flex flex-wrap items-center gap-1">{tagLine(note)}</div>}
    actions={editing !== note.id && <div className="flex items-center gap-1">
      <IconButton label="Copy note" size="icon-sm" className="text-muted-foreground" onClick={() => copyNote(note)}><Copy /></IconButton>
      {rowActions(note, <>
        <IconButton label="Edit note" size="icon-sm" className="text-muted-foreground" onClick={() => { setMenuFor(undefined); setEditing(note.id); }}><Pencil /></IconButton>
        <TagPicker account={note} tags={tags} has={(tag) => tagsOf(note).includes(tag)} toggle={(tag, on) => setTag(note, tag, on)} remove={deleteTag} />
        {moveButtons(note.id, index, visibleNotes.length)}
        <IconButton label="Delete note" size="icon-sm" className="text-muted-foreground hover:text-destructive" onClick={() => { setMenuFor(undefined); confirm({ title: "Delete this note?", message: "Deletes the note from this device.", action: "Delete", danger: true,
          run: async () => { if (await patchSettings("notes", notes.filter(({ id }) => id !== note.id))) done("Note deleted."); } }); }}><Trash2 /></IconButton>
      </>)}
      {pinButton(note)}
    </div>} />;
  const pinnedNotes = visibleNotes.filter(({ pinned }) => pinned).length;
  /** The notes sit in the header, so they stay on screen while the accounts scroll. Past a third of the
   * window they scroll on their own. */
  const noteSection = (visibleNotes.length > 0 || drafting) && <section aria-label="Notes" className="flex basis-full flex-col gap-2">
    <h2 className="text-xs font-medium text-muted-foreground">Notes</h2>
    <div className="-m-0.5 grid max-h-[33vh] content-start gap-list overflow-y-auto p-0.5 @5xl:grid-cols-2 @[96rem]:grid-cols-3">
      {visibleNotes.slice(0, pinnedNotes).map(noteCard)}
      {drafting && <NoteCard text="" cancel={() => setDrafting(false)} save={addNote} showMark={settings.showAvatars} markClassName="size-8" className="py-2" />}
      {visibleNotes.slice(pinnedNotes).map((note, index) => noteCard(note, pinnedNotes + index))}
    </div>
  </section>;

  return <Screen title="Accounts" tools={<IconButton label={selecting ? "Stop selecting" : "Select accounts"} className="text-muted-foreground" aria-pressed={selecting}
    onClick={() => { if (selecting) stopSelecting(); else setSelectMode(true); }}><ListChecks /></IconButton>} toolbar={<>
    <WidgetSlot name="accounts.toolbar" props={{}} />
    <label className="relative min-w-28 flex-1 basis-0">
      <span className="sr-only">Search accounts and notes by name, text, or tag</span>
      <Search className="pointer-events-none absolute top-1/2 left-2.5 size-4 -translate-y-1/2 text-muted-foreground" aria-hidden="true" />
      <Input type="search" name="search" value={search} placeholder="Search accounts…" spellCheck={false} aria-describedby={query ? "search-count" : undefined}
        className={cn("pl-8 [&::-webkit-search-cancel-button]:hidden", query && "pr-8 @3xl:pr-24")} onChange={(event) => setSearch(event.target.value)}
        onKeyDown={(event) => { if (event.key === "Escape" && search) { event.preventDefault(); setSearch(""); } }} />
      {query && <span className="absolute inset-y-0 right-1 flex items-center gap-2">
        <span id="search-count" className="sr-only text-xs text-muted-foreground tabular-nums @3xl:not-sr-only" aria-live="polite">{visible.length} of {inView.length}</span>
        <IconButton type="button" label="Clear search (Esc)" size="icon-xs" className="text-muted-foreground" onClick={() => setSearch("")}><X /></IconButton>
      </span>}
    </label>
    <Hint label={`View: ${view.label}. Next: ${nextView.label}`}>
      <Button variant="outline" className="gap-0 px-2" aria-label={`View: ${view.label}. Change to ${nextView.label}`} onClick={() => showView(nextView)}>
        {view.icon}
        <span className={cn("grid transition-[grid-template-columns,opacity] duration-200 ease-out motion-reduce:transition-none", viewNamed ? "grid-cols-[1fr] opacity-100" : "grid-cols-[0fr] opacity-0")}>
          <span className="overflow-hidden"><span className="pl-1.5">{view.short ?? view.label}</span></span>
        </span>
      </Button>
    </Hint>
    <AddMenu tags={tags} adding={adding} addAccount={() => void addAccount()} addGroup={() => newGroup([])} addNote={() => { setSearch(""); setDrafting(true); }}
      addTag={async (tag) => { if (await saveTag(tag)) done(`Created the ${tag.name} tag.`); }} removeTag={deleteTag} />
    {noteSection}
  </>}>
    {selecting && <Panel className="flex animate-in items-center gap-1 py-2 pr-2 pl-3 fade-in-0 slide-in-from-top-1">
      <span className="mr-auto text-sm font-medium" aria-live="polite">{selected.size ? `${selected.size} selected` : "Select accounts to join"}</span>
      {selected.size < visibleAccounts.length && <Button variant="ghost" size="sm" onClick={() => setSelected(new Set(visibleAccounts.map(({ id }) => id)))}>Select all</Button>}
      {joiningSelected.length
        ? <Button size="sm" variant="outline" onClick={() => cancelJoin(joiningSelected)} aria-label={`Cancel ${joiningSelected.length === 1 ? "the join" : `${joiningSelected.length} joins`}`}>
          <Spinner />{joinProgress && joinProgress.total > 1 ? `Joining ${joinProgress.done} of ${joinProgress.total}` : "Joining"} · Cancel
        </Button>
        : <Button size="sm" disabled={joining.length > 0 || selected.size === 0} onClick={() => join([...selected])}><Play />Join selected</Button>}
      <WidgetSlot name="accounts.selection" props={{}} />
      <IconButton label="Group the selected accounts" size="icon-sm" className="text-muted-foreground" disabled={selected.size === 0} onClick={() => newGroup([...selected])}><FolderPlus /></IconButton>
      <IconButton label="Stop selecting" size="icon-sm" onClick={stopSelecting}><X /></IconButton>
    </Panel>}

    {state.accounts.length + gameGroups.length === 0 ? <EmptyState icon={<Users />} title="No accounts" action={<Button onClick={() => void addAccount()} disabled={adding}><Plus />Add account</Button>} />
      : visibleAccounts.length + shownGroups.length === 0 ? query ? visibleNotes.length === 0 && <EmptyState icon={<Search />} title="No results" />
        : <EmptyState icon={view.icon} title={view.empty} action={<Button variant="outline" onClick={() => showView(views[0])}>Show all</Button>} />
        : <div className="grid content-start gap-list @5xl:grid-cols-2 @[96rem]:grid-cols-3">
          {pinnedGroups.length > 0 && <>{grouped && <h2 className="col-span-full text-xs font-medium text-muted-foreground">Pinned</h2>}{pinnedGroups.map(groupCard)}</>}
          {visibleAccounts.map((account, index) => <Fragment key={account.id}>
          {grouped && !(account.pinned && pinnedGroups.length > 0) && (index === 0 || index === firstUnpinned) && <h2 className={cn("col-span-full text-xs font-medium text-muted-foreground", (index > 0 || pinnedGroups.length > 0) && "mt-2")}>{account.pinned ? "Pinned" : "Other accounts"}</h2>}
          <AccountCard data-account-id={account.id} account={account}
          showAvatar={settings.showAvatars} avatarClassName={settings.compactMode ? "size-8" : "size-10"}
          onClick={(event) => rowClick(event, account.id)} onDoubleClick={(event) => rowClick(event, account.id)}
          className={cn("group transition-opacity", selecting && "cursor-pointer", settings.compactMode && "py-2", dragged === account.id && "opacity-50", ((over === account.id && dragged !== account.id) || selected.has(account.id)) && "ring-2 ring-ring")}
          leading={<>
            {dragHandle(account.id)}
            {selecting && <Checkbox checked={selected.has(account.id)} onCheckedChange={() => toggleSelection(account.id)} aria-label={`Select ${accountName(account)}`} />}
          </>}
          inline={<>
            {account.displayName && account.displayName !== account.name && <span className="truncate text-xs text-muted-foreground">@{account.name}</span>}
            {account.placeId && <Hint label={`Destination: ${placeLabel(state, account.placeId)} (${account.placeId})`}><Badge variant="outline" className="min-w-0 shrink text-muted-foreground">{targetUserId(account.placeId) === undefined ? <MapPin /> : <UserRound />}<span className="truncate">{placeLabel(state, account.placeId)}</span></Badge></Hint>}
            {presenceLabel(account) && <Hint label={presenceLabel(account)}><Badge variant="secondary" className="min-w-0 shrink"><PresenceMark account={account} small /><span className="truncate">{presenceShort(account)}</span></Badge></Hint>}
            {settings.compactMode && tagLine(account)}
            {settings.sortOrder === "last_played" && account.presence !== "playing" && <span className="shrink-0 text-xs text-muted-foreground"
              title={account.lastPlayedAt ? new Date(account.lastPlayedAt < 1_000_000_000_000 ? account.lastPlayedAt * 1000 : account.lastPlayedAt).toLocaleString() : undefined}>{relativeTime(account.lastPlayedAt)}</span>}
          </>}
          actions={<><div className="mr-1 flex items-center gap-1">
            {rowActions(account, <>
                  {moveButtons(account.id, index, visibleAccounts.length)}
                  <IconButton label={account.placeId ? "Change destination" : "Set destination"} size="icon-sm" className="text-muted-foreground"
                    onClick={() => { setMenuFor(undefined); searchDestinationFor(account.id); navigate("/accounts/places"); }}><MapPin /></IconButton>
                  {account.placeId && <IconButton label="Use default destination" size="icon-sm" className="text-muted-foreground" onClick={() => { setMenuFor(undefined); void setAccountPlace(account, null); }}><MapPinOff /></IconButton>}
                  <TagPicker account={account} tags={tags} has={(tag) => tagsOf(account).includes(tag)} toggle={(tag, on) => setTag(account, tag, on)} remove={deleteTag} />
                  {gameGroups.length ? <DropdownMenu>
                    <Hint label="Add to group"><DropdownMenuTrigger render={<Button variant="ghost" size="icon-sm" className="text-muted-foreground" aria-label="Add to group" />}><FolderInput /></DropdownMenuTrigger></Hint>
                    <DropdownMenuContent className="w-48">
                      {gameGroups.map((group) => <DropdownMenuCheckboxItem key={group.id} checked={group.accountIds.includes(account.id)}
                        onCheckedChange={(checked) => saveGroup({ ...group, accountIds: checked ? [...group.accountIds, account.id] : group.accountIds.filter((id) => id !== account.id) })}>
                        <span className="truncate">{group.name}</span>
                      </DropdownMenuCheckboxItem>)}
                      <DropdownMenuSeparator />
                      <DropdownMenuItem onClick={() => { setMenuFor(undefined); newGroup([account.id]); }}><FolderPlus />New group</DropdownMenuItem>
                    </DropdownMenuContent>
                  </DropdownMenu>
                    : <IconButton label="Add to a new group" size="icon-sm" className="text-muted-foreground" onClick={() => { setMenuFor(undefined); newGroup([account.id]); }}><FolderInput /></IconButton>}
                  <IconButton label="Remove" size="icon-sm" className="text-muted-foreground hover:text-destructive" onClick={() => { setMenuFor(undefined); confirm({ title: `Remove ${accountName(account)}?`, message: "Removes the account and its saved session from this device.", action: "Remove", danger: true, run: async () => { await bridge.removeAccount(account.id); done(`Removed ${accountName(account)}.`); await refresh(); } }); }}><Trash2 /></IconButton>
                </>)}
            {pinButton(account)}</div>
            {account.sessionExpired
              ? <Button variant="outline" size="sm" onClick={() => void signIn(account.id)} aria-label={`Sign in again as ${accountName(account)}`}><KeyRound />Sign in again</Button>
              : <Button variant="outline" size="sm" onClick={() => joining.includes(account.id) ? cancelJoin([account.id]) : join([account.id])}
                aria-label={joining.includes(account.id) ? `Cancel the join for ${accountName(account)}` : `Join as ${accountName(account)}`}>{joining.includes(account.id) ? <><Spinner />Cancel</> : <><Play />Join</>}</Button>}
          </>}>
          <WidgetSlot name="accounts.row" props={{ account }} wrap={(children) => <div className="mt-1 flex flex-wrap items-center gap-2">{children}</div>} />
          {settings.compactMode && query && noteFor(account, game) && matchAccount({ ...account, notes: noteFor(account, game) }, query) === "notes" && <p className="mt-0.5 truncate text-xs text-muted-foreground" title={noteFor(account, game)}>Note: {noteFor(account, game)}</p>}
          {!settings.compactMode && <div className="-mx-1 mt-0.5 flex min-w-0 flex-wrap items-center gap-1"><textarea key={game ?? ""} rows={1} name="notes" defaultValue={noteFor(account, game)} placeholder={tagsOf(account).length ? "…" : game ? `Add a note for ${placeLabel(state, game)}` : "Add a note"}
            aria-label={game ? `Notes for ${accountName(account)} in ${placeLabel(state, game)}` : `Notes for ${accountName(account)}`}
            className={cn("block max-h-16 min-w-0 max-w-full resize-none rounded-lg bg-transparent px-1 text-xs text-muted-foreground outline-none [field-sizing:content] placeholder:text-muted-foreground hover:bg-muted/50 focus-visible:bg-muted/50 focus-visible:ring-2 focus-visible:ring-ring", tagsOf(account).length ? "flex-none" : "flex-1")}
            onBlur={(event) => { if (event.target.value !== noteFor(account, game)) void bridge.updateAccountNotes(account.id, event.target.value, game).then(refresh).catch((error) => notify(failure(`The note wasn't saved. Does retrying help?`, error))); }} />{tagLine(account)}</div>}
        </AccountCard></Fragment>)}
          {otherGroups.length > 0 && <><h2 className={cn("col-span-full text-xs font-medium text-muted-foreground", (visibleAccounts.length > 0 || pinnedGroups.length > 0) && "mt-2")}>Groups</h2>{otherGroups.map(groupCard)}</>}
        </div>}
    <span className="sr-only" aria-live="polite">{adding ? "Roblox sign-in window open." : ""}</span>
    <div className="sticky bottom-0 z-10 -mx-6 mt-auto -mb-6 flex items-center gap-2 bg-background/90 px-6 pt-2 pb-6 backdrop-blur-sm">
      <Button variant="outline" className="min-w-0 flex-1 justify-start" onClick={() => navigate("/accounts/places")} title={destination?.name}
        aria-label={destination ? `${destination.verb} ${destination.name}. Change destination` : "Set a destination"}>
        {targetUserId(settings.placeId) === undefined ? <MapPin /> : <UserRound />}
        {destination ? <><span className="text-muted-foreground">{destination.verb}</span><span className="truncate">{destination.name}</span></> : "Set a destination"}
      </Button>
    </div>
  </Screen>;
}

const swatch = (color: TagColor, className = "size-2") => <span className={cn("shrink-0 rounded-full", tagColors[color], className)} aria-hidden="true" />;
const colorName = (color: TagColor) => color[0].toUpperCase() + color.slice(1);
/** Keeps typing in a field inside a menu from moving the menu's highlight. Escape, arrows, and Tab still reach the menu. */
const typeInMenu = (event: ReactKeyboardEvent<HTMLInputElement>) => { if (!["Escape", "ArrowDown", "ArrowUp", "Tab"].includes(event.key)) event.stopPropagation(); };
/** The first color no tag uses yet, or the next in turn once every color is used. */
const nextColor = (tags: AccountTag[]): TagColor => {
  const colors = Object.keys(tagColors) as TagColor[];
  return colors.find((color) => color !== "gray" && !tags.some((tag) => tag.color === color)) ?? colors[tags.length % colors.length];
};

/** A tag on an account or note. Its menu renames or recolors the tag, or takes it off. */
function TagChip({ tag, save, remove }: { tag: AccountTag; save: (tag: AccountTag) => void; remove: () => void }) {
  const rename = (value: string) => { const name = value.trim(); if (name && name !== tag.name) save({ ...tag, name }); };
  return <DropdownMenu>
    <DropdownMenuTrigger render={<button type="button" className={cn(badgeVariants({ variant: "outline" }), "min-w-0 shrink cursor-pointer text-muted-foreground hover:bg-muted")} aria-label={`Tag ${tag.name}`} />}>
      {swatch(tag.color)}<span className="truncate">{tag.name}</span>
    </DropdownMenuTrigger>
    <DropdownMenuContent className="w-48">
      <Input defaultValue={tag.name} maxLength={30} aria-label="Tag name" className="h-7 text-xs" onBlur={(event) => rename(event.currentTarget.value)}
        onKeyDown={(event) => { typeInMenu(event); if (event.key === "Enter") { event.preventDefault(); rename(event.currentTarget.value); } }} />
      <div role="group" aria-label="Color" className="flex justify-between py-1">
        {(Object.keys(tagColors) as TagColor[]).map((color) => <DropdownMenuItem key={color} aria-label={colorName(color)} aria-current={color === tag.color || undefined}
          className="size-7 justify-center rounded-full p-0" onClick={() => save({ ...tag, color })}>
          {swatch(color, cn("size-4", color === tag.color && "ring-2 ring-foreground ring-offset-2 ring-offset-popover"))}
        </DropdownMenuItem>)}
      </div>
      <DropdownMenuSeparator />
      <DropdownMenuItem onClick={remove}><X />Remove tag</DropdownMenuItem>
    </DropdownMenuContent>
  </DropdownMenu>;
}

/** The Add button's menu: an account, group, note, or tag. The tag menu also lists every tag, each with a button that deletes it. */
function AddMenu({ tags, adding, addAccount, addGroup, addNote, addTag, removeTag }: { tags: AccountTag[]; adding: boolean; addAccount: () => void; addGroup: () => void; addNote: () => void; addTag: (tag: AccountTag) => void; removeTag: (tag: AccountTag) => void }) {
  const [open, setOpen] = useState(false);
  const [text, setText] = useState("");
  const name = text.trim();
  const exists = tags.some((tag) => tag.name.toLowerCase() === name.toLowerCase());
  const field = useRef<HTMLInputElement>(null);
  /** A new note takes focus itself, and is discarded if the closing menu takes it back. */
  const toNote = useRef(false);
  const create = () => {
    if (!name || exists) return;
    addTag({ id: crypto.randomUUID(), name, color: nextColor(tags), accountIds: [] });
    setOpen(false);
  };
  return <DropdownMenu open={open} onOpenChange={(next) => { setOpen(next); if (next) { toNote.current = false; setText(""); } }}>
    <DropdownMenuTrigger render={<Button />}>{adding ? <Spinner /> : <Plus />}Add</DropdownMenuTrigger>
    <DropdownMenuContent align="end" className="w-40" finalFocus={() => !toNote.current}>
      <DropdownMenuItem disabled={adding} onClick={addAccount}><UserRound />Account</DropdownMenuItem>
      <DropdownMenuItem onClick={addGroup}><FolderPlus />Group</DropdownMenuItem>
      <DropdownMenuItem onClick={() => { toNote.current = true; addNote(); }}><StickyNote />Note</DropdownMenuItem>
      <DropdownMenuSub onOpenChange={(next) => { if (next) requestAnimationFrame(() => field.current?.focus()); }}>
        <DropdownMenuSubTrigger><Tag />Tag</DropdownMenuSubTrigger>
        <DropdownMenuSubContent className="w-48">
          <Input ref={field} value={text} maxLength={30} placeholder="Tag name" aria-label="Tag name" className="h-7 text-xs"
            onChange={(event) => setText(event.target.value)} onKeyDown={(event) => { typeInMenu(event); if (event.key === "Enter") { event.preventDefault(); create(); } }} />
          <DropdownMenuItem disabled={!name || exists} onClick={create}><Plus />{exists ? "Tag already exists" : "Create tag"}</DropdownMenuItem>
          {tags.length > 0 && <DropdownMenuSeparator />}
          {tags.map((tag) => <div key={tag.id} className="flex items-center gap-2 pl-2 text-sm">
            {swatch(tag.color)}<span className="min-w-0 flex-1 truncate">{tag.name}</span>
            <DropdownMenuItem aria-label={`Delete ${tag.name}`} title="Delete" className="size-7 shrink-0 justify-center p-0 text-muted-foreground" onClick={() => removeTag(tag)}><X /></DropdownMenuItem>
          </div>)}
        </DropdownMenuSubContent>
      </DropdownMenuSub>
    </DropdownMenuContent>
  </DropdownMenu>;
}

/** Adds tags to an account or note: type a name to create one, or check existing tags. Each tag can be deleted here. */
function TagPicker({ account, tags, has, toggle, remove }: { account: Account; tags: AccountTag[]; has: (tag: AccountTag) => boolean; toggle: (tag: AccountTag, on: boolean) => void; remove: (tag: AccountTag) => void }) {
  const [text, setText] = useState("");
  const name = text.trim();
  const shown = tags.filter((tag) => tag.name.toLowerCase().includes(name.toLowerCase()));
  const exact = tags.find((tag) => tag.name.toLowerCase() === name.toLowerCase());
  const add = () => {
    if (!name) return;
    if (exact) { if (!has(exact)) toggle(exact, true); }
    else toggle({ id: crypto.randomUUID(), name, color: nextColor(tags), accountIds: [] }, true);
    setText("");
  };
  const field = useRef<HTMLInputElement>(null);
  /** The menu focuses its first item when it opens, so the field takes focus a frame later. */
  return <DropdownMenu onOpenChange={(open) => { if (open) requestAnimationFrame(() => field.current?.focus()); else setText(""); }}>
    <Hint label="Add a tag"><DropdownMenuTrigger render={<Button variant="ghost" size="icon-sm" className="text-muted-foreground" aria-label={`Tags for ${accountName(account)}`} />}><Tag /></DropdownMenuTrigger></Hint>
    <DropdownMenuContent className="w-48">
      <Input ref={field} value={text} maxLength={30} placeholder="Find or create a tag" aria-label="Tag name" className="h-7 text-xs"
        onChange={(event) => setText(event.target.value)} onKeyDown={(event) => { typeInMenu(event); if (event.key === "Enter") { event.preventDefault(); add(); } }} />
      {(shown.length > 0 || (name && !exact)) && <DropdownMenuSeparator />}
      {shown.map((tag) => <DropdownMenuCheckboxItem key={tag.id} className="group/tag pr-8" checked={has(tag)} onCheckedChange={(checked) => toggle(tag, checked)}
        onKeyDown={(event) => { if (event.key === "Delete") { event.preventDefault(); remove(tag); } }}>
        {swatch(tag.color)}<span className="min-w-0 flex-1 truncate">{tag.name}</span>
        <Button variant="ghost" size="icon-xs" tabIndex={-1} aria-label={`Delete ${tag.name}`} title="Delete (Delete)" className="-my-1 text-muted-foreground opacity-0 hover:text-destructive group-hover/tag:opacity-100 group-data-highlighted/tag:opacity-100 pointer-coarse:opacity-100"
          onClick={(event) => { event.stopPropagation(); event.preventDefault(); remove(tag); }}><Trash2 /></Button>
      </DropdownMenuCheckboxItem>)}
      {name && !exact && <DropdownMenuItem onClick={add}><Plus /><span className="truncate">Create {name}</span></DropdownMenuItem>}
    </DropdownMenuContent>
  </DropdownMenu>;
}
