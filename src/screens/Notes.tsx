import { StickyNote } from "lucide-react";
import type { ReactNode } from "react";
import { cn } from "@/lib/utils";
import { Panel } from "@/shared";

/** The note symbol, where an account shows its avatar. */
const NoteMark = ({ className }: { className?: string }) => <span className={cn("grid shrink-0 place-items-center rounded-full bg-muted text-muted-foreground", className)} aria-hidden="true"><StickyNote className="size-1/2" /></span>;

/** A text note as a card, laid out like an account's. With `save`, it's a new note being written,
 * saved when the field loses focus. A saved note can't be edited, and with `copy`, selecting its text
 * copies it. */
export function NoteCard({ text, save, cancel, copy, showMark, markClassName, leading, inline, actions, className, ...props }: {
  text: string;
  save?: (text: string) => void;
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
      {save
        ? <textarea rows={1} name="note" maxLength={10_000} defaultValue={text} autoFocus placeholder="Write a note" aria-label="New note"
          className="-mx-1 block max-h-40 w-full min-w-0 resize-none rounded-lg bg-transparent px-1 text-sm outline-none [field-sizing:content] placeholder:text-muted-foreground hover:bg-muted/50 focus-visible:bg-muted/50 focus-visible:ring-2 focus-visible:ring-ring"
          onKeyDown={(event) => { if (event.key === "Escape") { event.preventDefault(); event.currentTarget.value = ""; cancel?.(); } }}
          onBlur={(event) => save(event.target.value.trim())} />
        : copy
          ? <button type="button" tabIndex={-1} title="Copy note" onClick={copy}
            className="-mx-1 block max-h-40 max-w-full cursor-copy overflow-y-auto rounded-lg px-1 text-left text-sm break-words whitespace-pre-line hover:bg-muted/50">{text}</button>
          : <p className="line-clamp-2 text-sm break-words whitespace-pre-line" title={text}>{text}</p>}
      {inline}
    </div>
    {actions}
  </Panel>;
}
