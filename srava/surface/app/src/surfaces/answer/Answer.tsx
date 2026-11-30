// The answer card: what the agent said, under what was asked, and while it
// works, a word for what it is doing. It decides nothing: the whole screen
// arrives from Rust.
//
// SPIKE (shadcn-stock, round 3): one `Card`, the way the cards in
// https://ui.shadcn.com/examples/cards are built — the question as the
// header's title, close as its action, the reply in the content set by the
// Typography page (`Blocks`), and opening it in the conversations panel as a
// footer action. The card is drawn in the design system's light mode,
// whatever the desktop's (`data-ds-mode`).
import { Maximize2, X } from "lucide-react"
import type { AnswerSaid, AnswerScreen } from "@/bindings"
import { Blocks, Para } from "@/components/srava/blocks"
import { Button } from "@/components/ui/button"
import { Card, CardAction, CardContent, CardFooter, CardHeader, CardTitle } from "@/components/ui/card"
import { Spinner } from "@/components/ui/spinner"
import { Field } from "./Field"
import "./answer.css"

function Face({ face }: { face: AnswerScreen["face"] }) {
  switch (face.kind) {
    case "nothing":
      return null
    case "message":
      return (
        <Para data-face="message">{face.text}</Para>
      )
    case "plain":
      return (
        <pre data-face="plain" className="break-words whitespace-pre-wrap">
          {face.text}
        </pre>
      )
    case "streaming":
      // Drawn in the shapes it will finish in, as they arrive: a
      // table is a table from its first row, never a line of pipes first.
      return <Blocks face="reply" blocks={face.blocks} />
    case "finished":
      return <Blocks blocks={face.blocks} />
    default:
      // A face kind this build does not know is shown plainly.
      return (
        <pre data-face="plain" className="break-words whitespace-pre-wrap">
          {JSON.stringify(face, null, 2)}
        </pre>
      )
  }
}

export function Answer({
  screen,
  field,
  say,
  body,
}: {
  screen: AnswerScreen | null
  /** The field, holding what the host last told it to, or `null` when closed. */
  field: { text: string } | null
  say: (said: AnswerSaid) => void
  body?: (node: HTMLDivElement | null) => void
}) {
  const shown = field ? null : screen
  // A reply to read somewhere larger: the card's own, of a prompt.
  const expandable = shown !== null && shown.reply !== null && shown.face.kind !== "nothing"
  return (
    <div data-ds-mode="light">
      <Card id="card" size="sm" className="max-h-answer w-answer">
        <CardHeader>
          {/* The question, held to two lines. */}
          <CardTitle id="heading" hidden={!shown?.heading} className="line-clamp-2">
            {shown?.heading ?? ""}
          </CardTitle>
          <CardAction>
            <Button id="close" variant="ghost" size="icon-sm" aria-label="Close" onClick={() => say({ kind: "dismissed" })}>
              <X />
            </Button>
          </CardAction>
        </CardHeader>
        {/* Scrolls only when there is more, opens at its first line, and is
            never scrolled to the end here. */}
        <CardContent id="body" ref={body} className="min-h-0 overflow-y-auto select-text">
          {field && (
            <Field
              shown={field}
              typed={(t) => say({ kind: "typed", text: t })}
              sent={(t) => say({ kind: "sent", text: t })}
              gaveUp={() => say({ kind: "gaveUp" })}
            />
          )}
          {shown && <Face face={shown.face} />}
          {/* While the agent works: one line, the spinner and the word Rust
              gave for what it is doing. No tool lines. The line is the live
              region, so a screen reader says the word. */}
          {shown?.working && (
            <p data-working role="status" className="flex items-center gap-2">
              <Spinner data-turning />
              {shown.working}
            </p>
          )}
        </CardContent>
        {expandable && (
          <CardFooter>
            <Button data-expand variant="ghost" size="sm" onClick={() => say({ kind: "expanded" })}>
              <Maximize2 />
              Open in conversations
            </Button>
          </CardFooter>
        )}
      </Card>
    </div>
  )
}
