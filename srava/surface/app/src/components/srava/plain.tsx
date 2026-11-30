// What has no drawing of its own, shown as the text it is and quieter than
// a reply: a face or output this build does not draw, and the agent's
// reasoning. Kept as written: line breaks held, long words broken.
import type { HTMLAttributes } from "react"
import { cn } from "@/lib/utils"

export function Plain({ as: Tag = "pre", className, ...props }: HTMLAttributes<HTMLElement> & { as?: "pre" | "p" }) {
  return <Tag className={cn("text-sm break-words whitespace-pre-wrap text-muted-foreground", className)} {...props} />
}
