// One line per tool call, by id, as the conversation draws it under an
// exchange's row. A new line slides in; one already there only changes its
// status. The lines there when the list first appears are drawn in place.
import { Check, X } from "lucide-react"
import { motion, MotionConfig } from "motion/react"
import { useState } from "react"
import type { Tool } from "@/bindings"
import { Badge } from "@/components/ui/badge"
import { Item, ItemContent, ItemGroup, ItemMedia, ItemTitle } from "@/components/ui/item"
import { Spinner } from "@/components/ui/spinner"
import { ms, px } from "@/design/token"

function Status({ status }: { status: string }) {
  if (status === "completed") return <Check />
  if (status === "failed") return <X />
  if (status === "in_progress") return <Spinner />
  return null
}

export function Tools({ lines }: { lines: Tool[] }) {
  const [first] = useState(() => new Set(lines.map((line) => line.id)))
  if (lines.length === 0) return null
  return (
    // Reduce Motion: the slide (a transform) drops out and the line simply
    // fades in — motion/react's own reading of the setting.
    <MotionConfig reducedMotion="user">
      <ItemGroup>
        {lines.map((line) => (
          <motion.div
            key={line.id}
            initial={first.has(line.id) ? false : { opacity: 0, x: -px("--tool-slide") }}
            animate={{ opacity: 1, x: 0 }}
            transition={{ duration: ms("--tool-enter") / 1000 }}
          >
            {/* A failed call reads differently. */}
            <Item size="xs" data-tool data-status={line.status} className="data-[status=failed]:text-destructive">
              <ItemMedia variant="icon">
                <Status status={line.status} />
              </ItemMedia>
              <ItemContent className="min-w-0">
                <ItemTitle className="min-w-0">
                  {line.badge && <Badge variant={line.status === "failed" ? "destructive" : "outline"}>{line.badge}</Badge>}
                  <span className="min-w-0 truncate">{line.title}</span>
                </ItemTitle>
              </ItemContent>
            </Item>
          </motion.div>
        ))}
      </ItemGroup>
    </MotionConfig>
  )
}
