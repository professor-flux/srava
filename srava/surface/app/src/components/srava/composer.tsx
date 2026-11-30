// The conversation's composer, as the design's `Composer` draws it: a pill
// holding the field, attach and send. shadcn's `InputGroup`, so the pill
// takes the field's focus ring. It draws; what is typed and when it sends
// are the page's.
import type { ComponentProps } from "react"
import { InputGroup, InputGroupTextarea } from "@/components/ui/input-group"
import { cn } from "@/lib/utils"

export function Composer({ className, ...props }: ComponentProps<typeof InputGroup>) {
  return <InputGroup className={cn("h-auto gap-1 rounded-full bg-popover py-2 pr-2 pl-4 shadow-none", className)} {...props} />
}

/** The field: one line, growing with what is written. */
export function ComposerField({ className, ...props }: ComponentProps<typeof InputGroupTextarea>) {
  return <InputGroupTextarea rows={1} autoComplete="off" className={cn("min-h-0 p-0 text-sm leading-5 md:text-sm", className)} {...props} />
}
