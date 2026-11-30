// The consent card. It draws the card it is told to draw and reports which
// option was pressed. Three obligations live here because nothing above can
// enforce them: every option, in its order; never an answer it was not
// given (no timer, no default; Escape presses only the option Rust named);
// one answer per card, and a held Escape repeating is not a press.
import { useEffect, useRef, useState } from "react"
import { flushSync } from "react-dom"
import type { ConsentCard } from "@/bindings"
import { BareCard, Command, Explanation, Permission } from "@/components/srava/consent-card"
import { Button } from "@/components/ui/button"
import { CardContent, CardDescription, CardFooter, CardHeader, CardTitle } from "@/components/ui/card"

type Choice = ConsentCard["choices"][number]

export function Consent({
  card,
  onChoose,
  escape,
}: {
  card: ConsentCard
  onChoose: (choice: Choice) => void
  escape: (press: (() => void) | null) => void
}) {
  const [answered, setAnswered] = useState(false)
  const buttons = useRef<(HTMLButtonElement | null)[]>([])
  const declining = card.choices.findIndex((c) => c.id === card.declines)

  useEffect(() => {
    escape(declining < 0 ? null : () => buttons.current[declining]?.click())
    return () => escape(null)
  }, [declining, escape])

  const press = (choice: Choice) => {
    // Synchronous, so the second of two quick presses lands on a dead button.
    flushSync(() => setAnswered(true))
    onChoose(choice)
  }

  return (
    <BareCard id="card" className="w-consent">
      <CardHeader>
        <CardTitle>{card.heading}</CardTitle>
        {/* Which session asks, so a person never answers for one they did
            not mean (turn-view/docs/design.md §1). srava's own card has none. */}
        {card.session !== null && (
          <CardDescription data-session className="truncate">
            asked in “{card.session}”
          </CardDescription>
        )}
      </CardHeader>
      <CardContent className="flex flex-col gap-2.5">
        {card.subject.text &&
          (card.subject.kind === "command" ? (
            <Command data-command>{card.subject.text}</Command>
          ) : (
            <Permission data-permission>{card.subject.text}</Permission>
          ))}
        <Explanation id="explanation" hidden={!card.explanation}>
          {card.explanation ?? ""}
        </Explanation>
      </CardContent>
      <CardFooter className="flex gap-2">
        {card.choices.map((choice, index) => (
          <Button
            // The agent's order is the identity: two options may share a label.
            key={index}
            ref={(node) => void (buttons.current[index] = node)}
            data-choice
            data-primary={choice.primary}
            size="sm"
            variant={choice.primary ? "default" : "secondary"}
            disabled={answered}
            onClick={() => press(choice)}
            // Out of Tab order: a stray Tab+Enter/Space meant for another
            // app that happens to have this window's focus must not press
            // an option. Escape is the only keyboard path to an answer.
            tabIndex={-1}
            className="min-w-0 flex-1 basis-0"
          >
            <span className="truncate">{choice.label}</span>
          </Button>
        ))}
      </CardFooter>
    </BareCard>
  )
}
