// The dark panel the sessions list and its conversation are drawn on, as
// the design's `Srava panel` draws it: its own ground, the panel's corner, the
// design's `shadow-xl`, and the panel's 600 tall (`h-150`) whatever it
// holds. The mode is the page's to set: its close button stands outside the
// panel and is drawn in the same one.
import type { ComponentProps } from "react"
import { cn } from "@/lib/utils"

export function Panel({ className, ...props }: ComponentProps<"div">) {
  return <div className={cn("flex h-150 overflow-hidden rounded-4xl bg-background text-foreground shadow-xl", className)} {...props} />
}
