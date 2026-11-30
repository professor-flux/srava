// The settings window's parts: its sheet, its titles, and the small lines a
// row says under itself. The rows themselves are stock `Item`s.
import { cva, type VariantProps } from "class-variance-authority"
import { Check } from "lucide-react"
import type { ComponentProps } from "react"
import { cn } from "@/lib/utils"

/** The window's ground, and the colour its words are in. */
export function SettingsSheet({ className, ...props }: ComponentProps<"main">) {
  return <main className={cn("bg-background text-foreground", className)} {...props} />
}

export function SheetTitle({ className, ...props }: ComponentProps<"h1">) {
  return <h1 className={cn("text-lg font-semibold", className)} {...props} />
}

export function SectionTitle({ className, ...props }: ComponentProps<"h2">) {
  return <h2 className={cn("text-sm font-medium text-muted-foreground", className)} {...props} />
}

const note = cva("text-sm", {
  variants: { tone: { plain: "", quiet: "text-muted-foreground", alert: "text-destructive" } },
  defaultVariants: { tone: "quiet" },
})

/** A line of small text a row says under itself: a hint (`quiet`), what
 * went wrong (`alert`), or a value shown as it is (`plain`). */
export function Note({
  as: Tag = "p",
  tone,
  className,
  ...props
}: ComponentProps<"p"> & VariantProps<typeof note> & { as?: "p" | "div" | "span" }) {
  return <Tag className={cn(note({ tone }), className)} {...props} />
}

/** That a change was saved: a check, and the word. */
export function SavedNote({ className, ...props }: ComponentProps<"p">) {
  return (
    <Note className={cn("flex items-center gap-1", className)} {...props}>
      <Check className="size-3" aria-hidden /> Saved
    </Note>
  )
}
