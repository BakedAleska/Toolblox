import { cn } from "@/lib/utils";
import type { ScreenLayoutProps } from "@/shared";

/** The width of Sparrow's own pages. Widget pages use the whole window instead. */
export const column = "max-w-4xl";

/** Unboxes the panels and setting rows inside it, for core pages shared with Toolblox. */
export const unboxed = "**:data-[slot=panel]:rounded-none **:data-[slot=panel]:bg-transparent **:data-[slot=panel]:px-0 **:data-[slot=panel]:ring-0 **:data-[slot=setting-row]:min-h-12 **:data-[slot=setting-row]:px-0 **:data-[slot=setting-row]:py-2";

/** Sparrow's page layout: a scrolling page under one slim title row, which a page without a title
 * leaves out. App-wide controls are in the status bar, so the row holds only the page's own. */
export function SparrowScreen({ title, actions, tools, iconTools, toolbar, children, className }: Omit<ScreenLayoutProps, "title"> & { title?: string }) {
  return <div className="h-full overflow-y-auto [scrollbar-gutter:stable]">
    <div data-slot="screen" className={cn("@container mx-auto flex min-h-full flex-col gap-2 px-6 pb-6", className)}>
      {title && <header data-slot="screen-header" className="sticky top-0 z-10 -mx-6 shrink-0 bg-background/90 px-6 pb-2 backdrop-blur-sm">
        <div className="flex h-11 items-center gap-1">
          {actions && <div className="-ml-2 flex">{actions}</div>}
          <h1 className="mr-auto min-w-0 truncate pr-2 text-sm font-medium">{title}</h1>
          {tools}
          {iconTools}
        </div>
        {toolbar && <div className="flex flex-wrap items-center gap-2">{toolbar}</div>}
      </header>}
      {children}
    </div>
  </div>;
}
