// The sessions panel's list column, as the design's `Conversations` draws it: a
// header naming it, with search (drawn, not wired) and a new conversation,
// and the rows under it, a rule between each two.
import { PenLine, Search } from "lucide-react"
import type { ComponentProps } from "react"
import { Button } from "@/components/ui/button"
import { Spinner } from "@/components/ui/spinner"
import { cn } from "@/lib/utils"
import { Glyph } from "./glyph"

/** The column, the list's 260 wide (`w-65`), the rail's rule on its edge. */
export function ListColumn({ className, ...props }: ComponentProps<"div">) {
  return <div className={cn("flex w-65 shrink-0 flex-col border-l border-border", className)} {...props} />
}

export function ListHeader({ title, asking, onNew }: { title: string; asking: boolean; onNew: () => void }) {
  return (
    <div data-header className="flex shrink-0 items-center justify-between bg-sidebar px-4 pt-5 pb-4">
      <p className="flex min-w-0 items-center gap-2 text-base font-semibold">
        <span className="truncate">{title}</span>
        {asking && <Spinner data-asking />}
      </p>
      <div className="flex shrink-0 gap-1.5">
        {/* Search is drawn, not yet wired: it takes no focus and says
            nothing, so it is not a control a person could find dead. */}
        <Glyph data-search aria-hidden glyph={Search} size="md" />
        {/* Where a new conversation starts, as in any chat. */}
        <Button data-new variant="ghost" size="icon-sm" aria-label="New conversation" onClick={onNew}>
          <PenLine />
        </Button>
      </div>
    </div>
  )
}

/** The rows, scrolling inside whatever the column leaves them. */
export function RowList({ className, ...props }: ComponentProps<"div">) {
  return <div role="list" tabIndex={-1} className={cn("flex min-h-0 flex-1 flex-col overflow-y-auto opacity-87 outline-none", className)} {...props} />
}

/** The rule between two rows. It gives way to a row that stands on a ground
 *  of its own on either side of it — the lit row, or the one under the
 *  pointer — so no rule is drawn against a filled box. The rule's room
 *  stays, so the rows do not move. */
export function RowRule() {
  return (
    <div
      aria-hidden
      className="shrink-0 px-4 [&:has(+[data-session]:is(:hover,[data-lit=true]))>div]:bg-transparent [[data-session]:is(:hover,[data-lit=true])+&>div]:bg-transparent"
    >
      <div className="h-px bg-border" />
    </div>
  )
}
