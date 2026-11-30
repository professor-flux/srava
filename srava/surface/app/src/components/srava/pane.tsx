// The light pane inside the panel, with the panel's ground showing round
// it, as the design's `Chat pane` draws it: a header naming the conversation,
// ruled off; the body, which scrolls; and room for the composer.
import type { ComponentProps } from "react"
import { cn } from "@/lib/utils"

export function Pane({ className, ...props }: ComponentProps<"div">) {
  return <div data-ds-mode="light" className={cn("flex flex-col overflow-hidden rounded-3xl bg-card text-foreground", className)} {...props} />
}

/** The pane's header, ruled off from what follows. */
export function PaneHeader({ className, ...props }: ComponentProps<"div">) {
  return (
    <div className="flex shrink-0 flex-col px-5">
      <div className={cn("flex items-center gap-2 border-b border-border py-4", className)} {...props} />
    </div>
  )
}

/** What the pane is, on one line. */
export function PaneTitle({ className, ...props }: ComponentProps<"p">) {
  return <p className={cn("truncate text-base font-semibold", className)} {...props} />
}

/** A second name beneath the title, quieter. */
export function PaneSubtitle({ className, ...props }: ComponentProps<"p">) {
  return <p className={cn("truncate text-sm leading-5 text-muted-foreground", className)} {...props} />
}

/** The pane's body: its exchanges, a step apart, scrolling. */
export function PaneBody({ className, ...props }: ComponentProps<"div">) {
  return <div className={cn("flex min-h-0 flex-1 flex-col gap-8 overflow-y-auto px-5 pt-4 pb-5 text-sm", className)} {...props} />
}
