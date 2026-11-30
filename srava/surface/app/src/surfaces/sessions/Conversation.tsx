// The conversation a person opened, as a pane inside the panel: a header
// naming it, each thing asked and what came of it, oldest first, and a field
// to write to the session. Nothing here makes a link of anything.
//
// Drawn as the design's `Chat pane` from srava's
// components (`components/srava`): the conversation's name over the agent's
// and a close, a rule under them; each question a bubble on the right; the
// agent's steps folded under a pill, or, while it works, a spinner and what
// it is doing; the reply as text on the pane; and the composer, a pill
// holding the field, attach and send. The page arranges them and writes
// layout only.
//
// It opens at its newest exchange, and goes there again when the person asks
// something new — their own action, never the agent's streaming, which
// leaves a reader where they are (surface/docs/conventions.md, Pages).
import { ArrowUp, Paperclip, X } from "lucide-react"
import { useLayoutEffect, useRef, useState } from "react"
import type { Conversation as Shown } from "@/bindings"
import { Asked } from "@/components/srava/asked"
import { Blocks } from "@/components/srava/blocks"
import { Composer, ComposerField } from "@/components/srava/composer"
import { Glyph } from "@/components/srava/glyph"
import { IconButton } from "@/components/srava/icon-button"
import { Pane, PaneBody, PaneHeader, PaneSubtitle, PaneTitle } from "@/components/srava/pane"
import { Plain } from "@/components/srava/plain"
import { StepsChip, StepsRunning } from "@/components/srava/steps"
import { Tools } from "@/components/srava/tools"
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from "@/components/ui/collapsible"
import { Empty, EmptyDescription, EmptyHeader } from "@/components/ui/empty"
import { Spinner } from "@/components/ui/spinner"

type Exchange = Shown["exchanges"][number]

function Note({ children, ...props }: { children: string } & Record<`data-${string}`, boolean>) {
  return (
    <Empty {...props}>
      <EmptyHeader>
        <EmptyDescription>{children}</EmptyDescription>
      </EmptyHeader>
    </Empty>
  )
}

// The reasoning and each tool call's line, under one row, closed until the
// person opens it. The row says what Rust gave it: while the turn runs, a
// spinner and what is current; once over, a pill counting the steps and
// naming the last call.
function Steps({ exchange, steps, running }: { exchange: Exchange; steps: string; running: boolean }) {
  const last = exchange.tools.at(-1)
  return (
    <Collapsible data-steps className="flex min-w-0 flex-col gap-2">
      <CollapsibleTrigger asChild>
        {running ? <StepsRunning data-running label={steps} /> : <StepsChip label={steps} last={last?.title ?? null} />}
      </CollapsibleTrigger>
      <CollapsibleContent className="flex flex-col gap-2">
        {exchange.thinking !== null && (
          <Plain as="p" data-thinking>
            {exchange.thinking}
          </Plain>
        )}
        <Tools lines={exchange.tools} />
      </CollapsibleContent>
    </Collapsible>
  )
}

// What the agent said: its reasoning and tool lines under one closed row;
// what has no drawing of its own, as text; then the reply, always in view,
// as text on the pane — answers are not bubbles.
function Answered({ exchange }: { exchange: Exchange }) {
  const { state } = exchange
  const running = state.state === "running"
  return (
    <div data-answered className="flex min-w-0 flex-col gap-3">
      {exchange.steps !== null && <Steps exchange={exchange} steps={exchange.steps} running={running} />}
      {exchange.steps === null && running && (
        <span data-running className="flex">
          <Spinner />
        </span>
      )}
      {exchange.plain.map((text, i) => (
        <Plain key={`${i}`} data-plain>
          {text}
        </Plain>
      ))}
      {exchange.blocks.length > 0 && <Blocks blocks={exchange.blocks} face={running ? "reply" : "finished"} on="pane" />}
      {state.state === "stopped" && <Note data-stopped>{state.why}</Note>}
    </div>
  )
}

export function Conversation({
  conversation,
  onAsk,
  onUnview,
}: {
  conversation: Shown
  onAsk: (id: string, text: string) => void
  onUnview: () => void
}) {
  const body = useRef<HTMLDivElement | null>(null)
  const [written, setWritten] = useState("")
  const open = conversation.standing === "open"
  // How many exchanges the body had when last taken to its end: it opens at
  // its newest, and a new exchange — the person asked, typed here or aloud —
  // goes there too. A reply streaming into the last one leaves the reader
  // where they are. Drawn afresh for each conversation (`key`).
  const followed = useRef<number | null>(null)
  const count = conversation.exchanges.length

  useLayoutEffect(() => {
    const node = body.current
    if (!node) return
    if (followed.current === null || count > followed.current) {
      node.scrollTop = node.scrollHeight
    }
    followed.current = count
  }, [count])

  const send = () => {
    if (!open || written.trim() === "") return
    // Named by the session it was written in, which is where it goes.
    onAsk(conversation.id, written)
    setWritten("")
  }

  return (
    // The pane, in the design system's light mode whatever the desktop's,
    // with the panel's ground showing around it.
    <Pane data-conversation className="w-conversation min-w-0 shrink-0 self-stretch">
      <PaneHeader>
        <div className="flex min-w-0 flex-1 flex-col gap-0.5">
          {/* What the person first asked, or the agent's title when nothing
              asked is known; never the identifier. */}
          <PaneTitle data-title>{conversation.title ?? "Untitled session"}</PaneTitle>
          {/* The agent's title, when it says something else: it is the
              agent's, and is not hidden. */}
          {conversation.agentTitle && <PaneSubtitle data-agent-title>{conversation.agentTitle}</PaneSubtitle>}
        </div>
        <IconButton data-unview glyph={X} aria-label="Close conversation" onClick={onUnview} />
      </PaneHeader>
      <PaneBody ref={body} data-body>
        {conversation.standing === "loading" && (
          <span data-opening className="flex">
            <Spinner />
          </span>
        )}
        {conversation.note !== null && <Note data-closed>{conversation.note}</Note>}
        {open && count === 0 && <Note data-empty>Nothing has been said in this session yet.</Note>}
        {conversation.exchanges.map((exchange, i) => (
          // A question and its answer stand a step apart; while the answer
          // is only the working line, it sits closer.
          <div
            key={`${i}`}
            data-exchange
            data-working={exchange.state.state === "running" && exchange.blocks.length === 0}
            className="flex flex-col gap-4 data-[working=true]:gap-3"
          >
            <Asked words={exchange.asked} mark={exchange.mark} />
            <Answered exchange={exchange} />
          </div>
        ))}
      </PaneBody>
      {/* The composer: the field, attach — drawn, not yet wired — and send,
          which waits for words and for an open session. */}
      <div className="flex shrink-0 flex-col px-4 pt-2 pb-4">
        <Composer>
          <ComposerField
            data-chat
            placeholder={conversation.placeholder}
            disabled={!open}
            value={written}
            onChange={(event) => setWritten(event.currentTarget.value)}
            onKeyDown={(event) => {
              // An Enter that ends an input method's composition is the
              // composition's, not a send; WebKit reports it after the
              // composition has ended, so only its keyCode (229) says so.
              const composing = event.nativeEvent.isComposing || event.nativeEvent.keyCode === 229
              if (event.key === "Enter" && !composing && !event.repeat) {
                event.preventDefault()
                send()
              }
            }}
          />
          <Glyph data-attach aria-hidden glyph={Paperclip} />
          <IconButton data-send glyph={ArrowUp} shape="round" aria-label="Send" disabled={!open || written.trim() === ""} onClick={send} />
        </Composer>
      </div>
    </Pane>
  )
}
