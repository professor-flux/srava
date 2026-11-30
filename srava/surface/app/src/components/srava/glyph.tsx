// An icon the design draws where nothing is wired yet — search, attach, the
// rail's add and settings — in a control's square. Hidden from the
// accessibility tree and taking no focus by whoever places it, so it is
// never a control a person finds dead.
import { cva, type VariantProps } from "class-variance-authority"
import type { LucideIcon } from "lucide-react"
import type { ComponentProps } from "react"
import { cn } from "@/lib/utils"

const glyph = cva("flex shrink-0 items-center justify-center", {
  variants: {
    size: {
      // As the composer's attach.
      sm: "size-7",
      // As the list header's search.
      md: "size-8",
    },
  },
  defaultVariants: { size: "sm" },
})

export function Glyph({ glyph: Icon, size, className, ...props }: ComponentProps<"span"> & VariantProps<typeof glyph> & { glyph: LucideIcon }) {
  return (
    <span className={cn(glyph({ size }), className)} {...props}>
      <Icon className="size-4" />
    </span>
  )
}
