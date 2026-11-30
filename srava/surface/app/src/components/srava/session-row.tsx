// One conversation in the list, as the design's `Row` draws it: when, then what,
// then a reply still coming, and a picture of what was marked. Every row is
// the same box, set in from the list's edges and from the rules above and
// below it, so nothing moves between resting, pointed at and lit: only its
// ground changes. The lit row — the one a person has open, or srava's
// current one — fills that box, as the design's `Conversation` draws it close
// around its words; the one under the pointer fills it fainter.
import { cva } from "class-variance-authority"
import type { ComponentProps } from "react"
import { Spinner } from "@/components/ui/spinner"
import { cn } from "@/lib/utils"

const row = cva(
  "m-2 flex shrink-0 cursor-pointer items-center gap-3 rounded-md py-2 pr-3 pl-2 text-left outline-none transition-colors duration-row-fade focus-visible:ring-3 focus-visible:ring-ring",
  {
    variants: {
      lit: { true: "bg-secondary", false: "hover:bg-muted" },
    },
  },
)

export function SessionRow({
  when,
  title,
  running,
  mark,
  lit,
  className,
  ...props
}: ComponentProps<"button"> & { when: string | null; title: string; running: string | null; mark: string | null; lit: boolean }) {
  return (
    <button type="button" data-lit={lit} className={cn(row({ lit }), className)} {...props}>
      <div className="flex min-w-0 flex-1 flex-col gap-1">
        {/* When before what, as a list of conversations is read. */}
        {when !== null && (
          <p data-updated className="truncate text-xs leading-4 text-muted-foreground">
            {when}
          </p>
        )}
        <p data-title className="line-clamp-2 text-sm leading-5 break-words text-foreground">
          {title}
        </p>
        {/* A reply still coming says so, with a loader, until it ends. */}
        {running !== null && (
          <p data-running className="flex min-w-0 items-center gap-1.5 text-xs leading-4 text-muted-foreground">
            <Spinner className="shrink-0" />
            <span className="min-w-0 truncate">{running}</span>
          </p>
        )}
      </div>
      {/* Only a prompt that marked something carries a picture: what was
          drawn over, cut out. */}
      {mark && <img data-mark src={mark} alt="What was marked" className="size-11 shrink-0 rounded-md object-cover" />}
    </button>
  )
}
