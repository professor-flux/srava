// The field a written gesture opens. Every `input` reports the whole field.
// Enter sends the question: letting go of the chord does not, since nothing
// can be typed while it is held. An Enter that ends a composition (an
// input method's) is the composition's, not a send — and WebKit reports that
// one after the composition has ended, so only its keyCode (229) says so.
// Escape gives up the utterance — not an empty one, and not a dismissal of
// the card. What it holds follows what the host shows, set only where it
// differs from what is typed, so the host showing back a person's own
// typing never moves their cursor (prompt-builder/docs/design.md §1).
import { useCallback, useEffect, useRef } from "react"
import { InputGroup, InputGroupAddon, InputGroupInput } from "@/components/ui/input-group"
import { Kbd } from "@/components/ui/kbd"

export function Field({
  shown,
  typed,
  sent,
  gaveUp,
}: {
  shown: { text: string }
  typed: (text: string) => void
  sent: (text: string) => void
  gaveUp: () => void
}) {
  // One listener and one focus per mount: the ref callback is stable, and it
  // reports through the latest `typed` rather than the one it was made with.
  const latest = useRef(typed)
  useEffect(() => {
    latest.current = typed
  })
  const node = useRef<HTMLInputElement | null>(null)
  const held = useRef(shown.text)
  useEffect(() => {
    held.current = shown.text
    if (node.current && node.current.value !== shown.text) node.current.value = shown.text
  }, [shown])
  const attach = useCallback((element: HTMLInputElement | null) => {
    node.current = element
    if (!element) return
    element.value = held.current
    const input = () => latest.current(element.value)
    element.addEventListener("input", input)
    element.focus()
    return () => element.removeEventListener("input", input)
  }, [])
  return (
    <InputGroup>
      <InputGroupInput
        data-field
        type="text"
        autoComplete="off"
        spellCheck={false}
        placeholder="what would you like to ask?"
        // The native event, not React's `onChange`: a value some other hand
        // set is still the field's whole contents.
        ref={attach}
        onKeyDown={(event) => {
          const composing = event.nativeEvent.isComposing || event.nativeEvent.keyCode === 229
          if (event.key === "Enter" && !composing && !event.repeat) {
            event.preventDefault()
            sent(event.currentTarget.value)
          } else if (event.key === "Escape") {
            event.stopPropagation()
            event.nativeEvent.stopPropagation()
            gaveUp()
          }
        }}
      />
      <InputGroupAddon align="inline-end">
        <Kbd>esc</Kbd>
      </InputGroupAddon>
    </InputGroup>
  )
}
