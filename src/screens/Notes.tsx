import { StickyNote } from "lucide-react";
import { useRef, type ReactNode } from "react";
import { cn } from "@/lib/utils";
import { Panel } from "@/shared";

/** The note symbol, where an account shows its avatar. */
const NoteMark = ({ className }: { className?: string }) => <span className={cn("grid shrink-0 place-items-center rounded-full bg-muted text-muted-foreground", className)} aria-hidden="true"><StickyNote className="size-1/2" /></span>;

const field = "-mx-1 block w-full min-w-0 rounded-lg bg-transparent px-1 text-sm outline-none placeholder:text-muted-foreground hover:bg-muted/50 focus-visible:bg-muted/50 focus-visible:ring-2 focus-visible:ring-ring";

/** A note's optional name and its text, saved when focus leaves both. A name without text becomes the text. */
function NoteFields({ name, text, save, cancel }: { name: string; text: string; save: (name: string, text: string) => void; cancel?: () => void }) {
  const nameField = useRef<HTMLInputElement>(null);
  const textField = useRef<HTMLTextAreaElement>(null);
  const cancelled = useRef(false);
  return <div className="flex flex-col gap-1" onKeyDown={(event) => { if (event.key === "Escape") { event.preventDefault(); cancelled.current = true; cancel?.(); } }}
    onBlur={(event) => {
      if (cancelled.current || event.currentTarget.contains(event.relatedTarget)) return;
      const newName = nameField.current?.value.trim() ?? "";
      const newText = textField.current?.value.trim() ?? "";
      save(newText ? newName : "", newText || newName);
    }}>
    <input ref={nameField} name="note-name" maxLength={100} defaultValue={name} placeholder="Name (optional)" aria-label="Note name" className={cn(field, "font-medium")}
      onKeyDown={(event) => { if (event.key === "Enter") { event.preventDefault(); textField.current?.focus(); } }} />
    <textarea ref={textField} rows={1} name="note" maxLength={10_000} defaultValue={text} autoFocus placeholder="Write a note" aria-label="Note" className={cn(field, "max-h-40 resize-none [field-sizing:content]")}
      onFocus={({ target }) => target.setSelectionRange(target.value.length, target.value.length)} />
  </div>;
}

/** A text note as a card, laid out like an account's. With `save`, its name and text are being
 * written. Otherwise they're read-only, and with `copy`, selecting the text copies it. */
export function NoteCard({ name = "", text, save, cancel, copy, showMark, markClassName, leading, inline, actions, className, ...props }: {
  name?: string;
  text: string;
  save?: (name: string, text: string) => void;
  /** Runs instead of saving when Escape is pressed. */
  cancel?: () => void;
  copy?: () => void;
  showMark: boolean;
  markClassName?: string;
  leading?: ReactNode;
  /** Tags under the text. */
  inline?: ReactNode;
  actions?: ReactNode;
  className?: string;
  "data-account-id"?: number;
}) {
  return <Panel className={cn("flex items-center gap-3 p-3", className)} {...props}>
    {leading}
    {showMark && <NoteMark className={markClassName} />}
    <div className="min-w-0 flex-1">
      {!save && name && <p className="truncate text-sm font-medium" title={name}>{name}</p>}
      {save
        ? <NoteFields name={name} text={text} save={save} cancel={cancel} />
        : copy
          ? <button type="button" tabIndex={-1} title="Copy note" onClick={copy}
            className={cn("-mx-1 block max-h-40 max-w-full cursor-copy overflow-y-auto rounded-lg px-1 text-left text-sm break-words whitespace-pre-line hover:bg-muted/50", name && "text-muted-foreground")}>{text}</button>
          : <p className={cn("text-sm break-words whitespace-pre-line", name ? "line-clamp-1 text-muted-foreground" : "line-clamp-2")} title={text}>{text}</p>}
      {inline}
    </div>
    {actions}
  </Panel>;
}
