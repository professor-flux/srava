// The listening panel's parts: one row, three bars and one line. Every
// length is Rust's (`screens::listening`), named in the theme (`px-hud-x`,
// `w-wave-bar`); the page only arranges them.
import { cva } from "class-variance-authority"
import type { ComponentProps } from "react"
import { cn } from "@/lib/utils"

/** The panel's row: its padding, and the rail the waveform stands in. */
export function Hud({ className, ...props }: ComponentProps<"div">) {
  return <div className={cn("relative flex size-full items-center py-hud-y pr-hud-x pl-wave-rail", className)} {...props} />
}

// Dots at rest, bars while the room is loud. A new height is a movement,
// not a jump, settling before the next report; once the gesture has stopped
// listening nothing moves (`screens::listening`).
const bar = cva("block w-wave-bar rounded-full bg-foreground", {
  variants: { still: { true: "transition-none", false: "transition-height duration-wave ease-wave" } },
})

/** The three bars, each the height Rust reported, never below the
 * `--wave-bar` floor Rust holds — a bar that fell to nothing would read as
 * "dead" where a row of dots reads as "on, and hearing nothing". `style` is
 * a CSSOM write, which the CSP's `style-src 'self'` allows; a `style=`
 * attribute in the HTML would not be. */
export function Waveform({
  bars,
  still,
  className,
  ...props
}: ComponentProps<"div"> & { bars: (number | null)[]; still: boolean }) {
  return (
    <div className={cn("absolute left-hud-x flex h-hud-line items-center gap-wave-gap", className)} {...props}>
      {bars.map((height, index) => (
        // Three fixed bars: the index is the identity.
        <i key={index} className={bar({ still })} style={{ height: height ?? 0 }} />
      ))}
    </div>
  )
}

/** The line, truncated from the head so the words still being spoken stay
 * visible: it runs right to left, its words left to right. Clipped, never
 * ellipsised — an ellipsis on a right-to-left line is a "…" in front of
 * what a person just said, srava putting words in their mouth. */
export function LiveLine({
  span,
  children,
  className,
  ...props
}: ComponentProps<"p"> & { span?: (node: HTMLSpanElement | null) => void }) {
  return (
    <p
      className={cn(
        "h-hud-line overflow-hidden text-left text-sm leading-hud-line font-medium text-clip whitespace-nowrap direction-rtl",
        className,
      )}
      {...props}
    >
      <span ref={span} className="direction-ltr-embedded">
        {children}
      </span>
    </p>
  )
}
