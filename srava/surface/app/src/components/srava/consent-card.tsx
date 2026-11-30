// The consent card's parts. The window's material is the card's only edge
// and ground (appkit.rs rounds it to --card-corner), so the card draws
// neither: an outline of its own, at a tighter radius, shows as a dark arc
// outside the material at every corner.
import type { ComponentProps } from "react"
import { Card, CardDescription } from "@/components/ui/card"
import { cn } from "@/lib/utils"

export function BareCard({ className, ...props }: ComponentProps<typeof Card>) {
  return <Card className={cn("rounded-none border-0 bg-transparent shadow-none ring-0", className)} {...props} />
}

/** A command, as it will run. Never truncated: it stops at the ceiling and
 * scrolls, from its first line — the tail of a command is not what is
 * consented to. */
export function Command({ className, ...props }: ComponentProps<"pre">) {
  return (
    <pre
      className={cn("max-h-24 overflow-y-auto whitespace-pre-wrap font-mono text-sm wrap-anywhere select-text", className)}
      {...props}
    />
  )
}

/** What a permission grants, in a sentence. */
export function Permission({ className, ...props }: ComponentProps<"p">) {
  return <p className={cn("font-semibold", className)} {...props} />
}

/** Why the agent asks, held to the lines the card has room for. */
export function Explanation({ className, ...props }: ComponentProps<typeof CardDescription>) {
  return <CardDescription className={cn("line-clamp-explanation", className)} {...props} />
}
