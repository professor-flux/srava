// The pane's small buttons, as the design draws them: an icon on the
// secondary fill, square (close) or round (send). shadcn's `Button`, at the
// design's 28px with its 16px icon.
import { cva, type VariantProps } from "class-variance-authority"
import type { LucideIcon } from "lucide-react"
import type { ComponentProps } from "react"
import { Button } from "@/components/ui/button"
import { cn } from "@/lib/utils"

const iconButton = cva("size-7 shrink-0", {
  variants: { shape: { square: "rounded-sm", round: "rounded-full" } },
  defaultVariants: { shape: "square" },
})

export function IconButton({
  glyph: Glyph,
  shape,
  className,
  ...props
}: Omit<ComponentProps<typeof Button>, "variant" | "size" | "asChild"> & VariantProps<typeof iconButton> & { glyph: LucideIcon }) {
  return (
    <Button variant="secondary" size="icon-xs" className={cn(iconButton({ shape }), className)} {...props}>
      <Glyph className="size-4" />
    </Button>
  )
}
