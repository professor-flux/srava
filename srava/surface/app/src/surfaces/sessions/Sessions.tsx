// The sessions panel: the conversations a person has had with the agent,
// newest first, each by when and what it is, and the one they opened beside
// them. Two obligations live here because nothing above can enforce them: an
// empty list and a failed request are drawn as the different facts they are,
// and a session is picked by the identifier it was drawn with, never by its
// position in a list the agent orders.
//
// Drawn as the design's `Srava panel` from
// srava's components (`components/srava`): the rail, the list column under
// its header, each row when and what with a rule between rows, and the
// opened conversation's pane. The page arranges them and writes layout
// only. The panel is drawn in the design system's dark mode and the
// conversation in its light mode (`data-ds-mode`), whatever the desktop's.
//
// Opening a conversation, the panel springs wider and the pane slides out
// from behind the list, then the panel eases back to its centre; closing is
// the same, run backwards. All of it happens inside the page: the window is
// as wide as the open panel whenever it is up (`--sessions-open-width`), so
// no motion ever waits on the window being resized.
import { ChevronDown, Ellipsis, MessagesSquare, X } from "lucide-react"
import { motion, useReducedMotion } from "motion/react"
import { Fragment, useEffect, useState } from "react"
import type { SessionsPanel } from "@/bindings"
import { Panel } from "@/components/srava/panel"
import { Rail } from "@/components/srava/rail"
import { ListColumn, ListHeader, RowList, RowRule } from "@/components/srava/session-list"
import { SessionRow } from "@/components/srava/session-row"
import { Alert, AlertDescription } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from "@/components/ui/empty"
import { ms, px } from "@/design/token"
import { Conversation } from "./Conversation"
import { grow, settle, slide } from "./motion"
import "./sessions.css"
import { when } from "./when"

type Row = SessionsPanel["rows"][number]

// The close button, faded in by motion.
const MotionButton = motion.create(Button)

export function Sessions({
  panel,
  onChoose,
  onLoad,
  onNew,
  onMore,
  onClose,
  onAsk,
  onUnview,
}: {
  panel: SessionsPanel
  onChoose: (id: string) => void
  onLoad: (id: string) => void
  onNew: () => void
  onMore: () => void
  onClose: () => void
  onAsk: (id: string, text: string) => void
  onUnview: () => void
}) {
  // Peeking from under the notch: a square handle whose chevron says the
  // panel comes down from here. The click that opens it is the host's to
  // see — a peek takes no click itself, so the button is drawn as a div.
  if (panel.peeking) {
    return (
      <Button asChild variant="outline" size="icon">
        <div id="card" data-handle data-ds-mode="dark">
          <ChevronDown aria-label="Open conversations" />
        </div>
      </Button>
    )
  }

  return <Open {...{ panel, onChoose, onLoad, onNew, onMore, onClose, onAsk, onUnview }} />
}

type Where = "open" | "closed"

function Open({
  panel,
  onChoose,
  onLoad,
  onNew,
  onMore,
  onClose,
  onAsk,
  onUnview,
}: {
  panel: SessionsPanel
  onChoose: (id: string) => void
  onLoad: (id: string) => void
  onNew: () => void
  onMore: () => void
  onClose: () => void
  onAsk: (id: string, text: string) => void
  onUnview: () => void
}) {
  const { conversation } = panel
  // The conversation last shown, kept while the panel closes over it so the
  // pane slides away rather than vanishing.
  const [kept, setKept] = useState(conversation)
  if (conversation !== null && conversation !== kept) setKept(conversation)
  const shown = conversation ?? kept
  const closing = conversation === null && kept !== null
  const target: Where = conversation ? "open" : "closed"
  const [resting, setResting] = useState<Where>(target)
  const reduce = useReducedMotion() ?? false

  // Where the panel rests, in the widest window it is drawn in: closed it is
  // the rail and the list alone, centred; open it fills it.
  const wide = px("--sessions-open-width")
  const narrow = px("--sessions-panel-width")
  const width = target === "open" ? wide : narrow
  const x = target === "open" ? 0 : (wide - narrow) / 2

  const settled = () => {
    setResting(target)
    if (target === "closed" && kept !== null) setKept(null)
  }

  // One window, measured whole, as wide as the open panel. Closed, the
  // panel hangs centred in it with its close button beside it; with a
  // conversation open — or closing — the panel fills it, and the pane's own
  // close stands for the panel's. A conversation is its own: another
  // session's opens with its own field, never with what was written in the
  // last.
  return (
    <div id="card" className="flex w-sessions-open justify-center">
      <div
        data-stage
        data-moving={target !== resting || undefined}
        data-closing={closing || undefined}
        className="flex w-sessions-open shrink-0 items-start"
      >
        {/* Width and place on one element, so the panel is settled only
            once both have come to rest. */}
        <motion.div
          data-ds-mode="dark"
          className="relative shrink-0 will-change-transform"
          initial={false}
          animate={{ width, x }}
          transition={
            reduce ? { duration: 0 } : { width: grow, x: { ...settle, delay: ms("--pane-settle-delay") / 1000 } }
          }
          onAnimationComplete={settled}
        >
          {/* Nothing in here gives way as the panel's width moves: every
              column keeps its own, and the panel's edge uncovers them. */}
          <Panel data-panel className="w-full">
            <Rail />
            <List {...{ panel, onChoose, onLoad, onNew, onMore }} />
            {shown && (
              <motion.div
                className="my-2 mr-2 ml-1 flex shrink-0"
                inert={closing}
                initial={reduce ? false : { opacity: 0, x: -px("--pane-slide") }}
                animate={closing ? { opacity: 0, x: -px("--pane-slide") } : { opacity: 1, x: 0 }}
                transition={reduce ? { duration: 0 } : slide}
              >
                <Conversation key={shown.id} conversation={shown} onAsk={onAsk} onUnview={onUnview} />
              </motion.div>
            )}
          </Panel>
          {/* A panel a person opened is one they can put down. Escape and a
              click elsewhere do it too, but a panel whose only ways out are
              ones nobody was told about traps the person who opened it. */}
          {!shown && (
            <MotionButton
              initial={reduce ? false : { opacity: 0 }}
              animate={{ opacity: 1 }}
              transition={reduce ? { duration: 0 } : slide}
              data-close
              variant="outline"
              size="icon-sm"
              aria-label="Close"
              onClick={onClose}
              className="absolute top-0 left-full ml-2"
            >
              <X />
            </MotionButton>
          )}
        </motion.div>
      </div>
    </div>
  )
}

function List({
  panel,
  onChoose,
  onLoad,
  onNew,
  onMore,
}: {
  panel: SessionsPanel
  onChoose: (id: string) => void
  onLoad: (id: string) => void
  onNew: () => void
  onMore: () => void
}) {
  const { listing } = panel
  const now = useNow()

  return (
    // Held to the panel's height: the list scrolls inside whatever the
    // header and "Show more" leave of it.
    <ListColumn data-list-column>
      <ListHeader title="Conversations" asking={panel.asking} onNew={onNew} />

      {/* Never scrolled to the end: a list opens at its first row. */}
      <RowList data-list>
        <Listing {...{ panel, onChoose, onLoad, now }} />
      </RowList>

      {/* A list cut short that offers no way to see the rest reads as the
          agent having forgotten a person's older work. */}
      {listing.state === "listed" && listing.more && (
        <div className="flex shrink-0 flex-col p-1">
          <Button data-more variant="ghost" size="sm" disabled={panel.asking} onClick={onMore} className="justify-start">
            <Ellipsis />
            Show more
          </Button>
        </div>
      )}
    </ListColumn>
  )
}

// What the list holds: why the last thing asked for was refused (over the
// rows, not instead of them, so a person can pick again without asking
// twice), then one of three different facts — nothing asked for, a failure,
// no conversations — or the rows, a rule between each and the next.
function Listing({
  panel,
  onChoose,
  onLoad,
  now,
}: {
  panel: SessionsPanel
  onChoose: (id: string) => void
  onLoad: (id: string) => void
  now: Date
}) {
  const { listing, rows } = panel
  return (
    <>
      {panel.refused && (
        <div className="px-4 pb-2">
          <Alert data-refused variant="destructive">
            <AlertDescription>{panel.refused}</AlertDescription>
          </Alert>
        </div>
      )}
      {/* A failure drawn as an empty list would tell a person the one thing
          they cannot act on. */}
      {listing.state === "failed" && (
        <div className="px-4 pb-2">
          <Alert data-failed variant="destructive">
            <AlertDescription>{listing.why}</AlertDescription>
          </Alert>
        </div>
      )}
      {listing.state === "unasked" && !panel.asking && rows.length === 0 && (
        <Empty data-unasked>
          <EmptyHeader>
            <EmptyDescription>Nothing has been asked for yet.</EmptyDescription>
          </EmptyHeader>
        </Empty>
      )}
      {listing.state === "listed" && rows.length === 0 && (
        <Empty data-empty>
          <EmptyHeader>
            <EmptyMedia variant="icon">
              <MessagesSquare />
            </EmptyMedia>
            <EmptyTitle>No conversations yet.</EmptyTitle>
            <EmptyDescription>Ask srava something and it shows up here.</EmptyDescription>
          </EmptyHeader>
        </Empty>
      )}
      {/* In the order the host decided (`screens::sessions::rows`). */}
      {rows.map((row, i) => (
        <Fragment key={row.id}>
          {i > 0 && <RowRule />}
          <SessionRow
            data-session
            data-open={row.open}
            data-current={row.current}
            aria-current={row.current || undefined}
            when={worked(row.at, now)}
            title={row.title}
            running={row.running}
            mark={row.mark}
            // The row a person has open, or srava's current one.
            lit={row.current || row.id === panel.conversation?.id}
            // Picked by the identifier it was drawn with, never by where it
            // sits: the agent orders the list. One srava holds open is
            // chosen; any other is loaded. Picked by a click, or Enter or
            // Space on a focused row, never by focus alone.
            onClick={() => (row.open ? onChoose(row.id) : onLoad(row.id))}
          />
        </Fragment>
      ))}
    </>
  )
}

// The time now, read at each drawing and again every `--when-tick` while
// the list is drawn, so "5 minutes ago" does not stay five minutes ago.
function useNow(): Date {
  const [, tick] = useState(0)
  useEffect(() => {
    const ticking = window.setInterval(() => tick((n) => n + 1), ms("--when-tick"))
    return () => window.clearInterval(ticking)
  }, [])
  return new Date()
}

// When a row was worked in, as the host decided it: an instant or the
// agent's spelling, read in the person's locale (`when`), or words as they
// are.
function worked(at: Row["at"], now: Date): string | null {
  if (at === null) return null
  switch (at.kind) {
    case "instant":
      return when(new Date(at.ms).toISOString(), now)
    case "agent":
      return when(at.text, now)
    case "words":
      return at.text
  }
}
