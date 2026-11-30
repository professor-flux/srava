// The row a turn's reasoning and tool lines fold under, as the design draws it:
// while the turn runs, `Working` — a spinner and what is current; once it
// is over, `Steps` — a pill counting the steps and naming the last call,
// its chevron turning as it opens. Either is a Collapsible's trigger, so
// each forwards every prop it is given.
import { ChevronRight } from "lucide-react"
import type { ComponentProps } from "react"
import { Badge } from "@/components/ui/badge"
import { Spinner } from "@/components/ui/spinner"
import { cn } from "@/lib/utils"

export function StepsRunning({ label, className, ...props }: ComponentProps<"button"> & { label: string }) {
  return (
    <button
      type="button"
      className={cn(
        "flex max-w-full min-w-0 cursor-pointer items-center gap-2 self-start text-sm leading-5 text-muted-foreground outline-none focus-visible:ring-3 focus-visible:ring-ring",
        className,
      )}
      {...props}
    >
      <Spinner className="shrink-0" />
      <span data-steps-label className="min-w-0 truncate">
        {label}
      </span>
    </button>
  )
}

export function StepsChip({ label, last, className, ...props }: ComponentProps<"button"> & { label: string; last: string | null }) {
  return (
    <Badge asChild variant="outline" className={cn("h-6 max-w-full min-w-0 cursor-pointer self-start bg-popover font-semibold", className)}>
      <button type="button" {...props}>
        <ChevronRight className="transition-transform group-data-[state=open]/badge:rotate-90" />
        <span className="min-w-0 truncate">
          <span data-steps-label>{label}</span>
          {last !== null && ` · ${last}`}
        </span>
      </button>
    </Badge>
  )
}
