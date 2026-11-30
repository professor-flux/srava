import { beforeAll, expect, test } from "vitest"
import { userEvent } from "vitest/browser"
import type { SessionsPanel } from "@/bindings"
import { mockHost, type Posted, tell } from "@/test/host"
import { contrast, groundOf, onDesktop } from "@/test/scheme"
import { draw, listedOver, moving, session } from "@/test/sessions"
import { start } from "./wire"

let posted: Posted[]
const quiet = (p: Posted) => p.said.kind === "measured"
const rows = () => [...document.querySelectorAll<HTMLElement>("[data-session]")]
/** The nth row, asserted present: a missing row is the failure, not a crash. */
const row = (n: number) => {
  const found = rows()[n]
  expect(found, `row ${n}`).toBeDefined()
  return found as HTMLElement
}
const escape = (repeat = false) => window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", repeat }))
const said = () => posted.filter((p) => !quiet(p)).map((p) => p.said)

const both = () => [
  session("s1", { cwd: "/work/one", at: { kind: "agent", text: "2026-09-22T10:00:00Z" }, open: true, current: true }),
  session("s2"),
]

const listed = (over: Partial<SessionsPanel> = {}): SessionsPanel => listedOver(both(), over)

beforeAll(async () => {
  posted = mockHost()
  const root = document.createElement("div")
  // As the page's own html names it, so its stylesheet reaches it.
  root.id = "root"
  document.body.append(root)
  await start(root)
  await document.fonts.ready
})

test("says ready once it routes what it is told", () => {
  expect(posted[0]).toMatchObject({ said: { kind: "ready" }, receiving: true })
})

test("a kind that is not the sessions panel's changes nothing", async () => {
  await draw(listed())
  tell({ kind: "card", value: { heading: "not mine" } })
  expect(rows()).toHaveLength(2)
  expect(document.body.textContent).not.toContain("not mine")
})

test("every session the agent listed is drawn", async () => {
  await draw(listed())
  expect(rows()).toHaveLength(2)
  expect(document.body.textContent).toContain("the first")
  // A session with no title is shown by where it works, never by the
  // identifier, which is the agent's to choose and is not a name.
  expect(document.body.textContent).toContain("/work/two")
})

/** The rows are drawn in the host's order, the current one marked. */
test("the rows are drawn in the host's order, and the current one is marked", async () => {
  const rows3 = [session("s3", { title: "New conversation", open: true, current: true }), ...both().map((r) => ({ ...r, current: false }))]
  await draw(listed({ rows: rows3 }))
  expect(rows()).toHaveLength(3)
  expect(row(0).dataset.current).toBe("true")
  expect(row(1).dataset.current).toBe("false")
  expect(rows().map((r) => r.querySelector("[data-title]")?.textContent)).toEqual(["New conversation", "the first", "/work/two"])
})

/** Choosing a session posts a choice, by identifier. */
test("choosing_an_open_session_posts_a_choice_by_its_identifier", async () => {
  await draw(listed({ rows: [session("s3", { title: "New conversation", open: true }), ...both()] }))
  row(0).click()
  expect(said().at(-1)).toEqual({ kind: "choose", id: "s3" })
})

/** A listed session srava holds open is chosen; any other is loaded. */
test("choosing_a_listed_session_chooses_it_if_open_and_loads_it_if_not", async () => {
  await draw(listed())
  row(0).click()
  expect(said().at(-1)).toEqual({ kind: "choose", id: "s1" })
  row(1).click()
  expect(said().at(-1)).toEqual({ kind: "load", id: "s2" })
})

test("a row offers no resume, and nothing that closes the session", async () => {
  await draw(listed())
  expect(document.querySelector("[data-resume]")).toBeNull()
  expect(document.querySelector("[data-close-session]")).toBeNull()
})

test("a row reads when, then what, and nothing more: not how its reply began, nor where it works", async () => {
  const now = new Date()
  await draw(
    listed({
      rows: [
        session("s1", {
          title: "What is this image.",
          at: { kind: "agent", text: now.toISOString() },
          cwd: "/work/one",
          open: true,
          reply: "This is image of a city.",
        }),
      ],
    }),
  )
  const parts = [...row(0).querySelectorAll<HTMLElement>("[data-updated], [data-title]")]
  const named = (part: HTMLElement) => ["updated", "title"].find((name) => name in part.dataset)
  expect(parts.map(named)).toEqual(["updated", "title"])
  expect(parts[0]?.textContent).toBe("Just now")
  expect(row(0).textContent, "the reply's start is drawn").not.toContain("This is image of a city.")
  expect(row(0).textContent, "where it works is drawn").not.toContain("/work/one")
  expect(row(0).querySelector("[data-mark]"), "nothing was marked").toBeNull()
})

test("a conversation still being answered says so, with a loader", async () => {
  const running = "This task is in progress."
  await draw(listed({ rows: [session("s9", { title: "being answered", running, reply: "half an ans" })] }))
  expect(row(0).querySelector("[data-running]")?.textContent).toBe(running)
  expect(row(0).querySelector("[data-running] svg"), "a loader").not.toBeNull()
  expect(row(0).querySelector("[data-reply]"), "a reply still coming is not its preview").toBeNull()
})

test("only a prompt that marked something shows what was marked", async () => {
  const mark = "data:image/png;base64,iVBORw0KGgo="
  await draw(
    listed({
      rows: [session("s1", { title: "marked", reply: "a city", mark }), session("s2", { title: "not marked" })],
    }),
  )
  expect(row(0).querySelector<HTMLImageElement>("[data-mark]")?.getAttribute("src")).toBe(mark)
  expect(row(1).querySelector("[data-mark]")).toBeNull()
})

/**
 * An empty list and a failed request are different facts, and the page draws
 * them as different things. A failure drawn as "no sessions" would tell a
 * person the one thing they cannot act on.
 */
test("carried_an_empty_list_and_a_failure_are_drawn_differently", async () => {
  await draw(listed({ listing: { state: "listed", more: false }, rows: [] }))
  expect(document.querySelector("[data-empty]")).not.toBeNull()
  expect(document.querySelector("[data-failed]")).toBeNull()
  expect(rows()).toHaveLength(0)

  await draw(listed({ listing: { state: "failed", why: "session/list is not supported" }, rows: [] }))
  expect(document.querySelector("[data-failed]")).not.toBeNull()
  expect(document.querySelector("[data-empty]")).toBeNull()
  expect(document.body.textContent).toContain("session/list is not supported")
})

/** A refusal stands over the list without taking it down. */
test("carried_a_refusal_is_shown_beside_the_lists", async () => {
  await draw(listed({ refused: "no such session" }))
  expect(document.querySelector("[data-refused]")?.textContent).toContain("no such session")
  expect(rows()).toHaveLength(2)
})

test("nothing asked for yet reads as nothing asked for, not as no sessions", async () => {
  await draw(listed({ listing: { state: "unasked" }, asking: false, rows: [] }))
  expect(document.querySelector("[data-unasked]")).not.toBeNull()
  expect(document.querySelector("[data-empty]")).toBeNull()
  expect(document.querySelector("[data-failed]")).toBeNull()
})

test("a panel that is asking says so", async () => {
  await draw(listed({ asking: true }))
  expect(document.querySelector("[data-asking]")).not.toBeNull()
})

test("a new conversation is posted as new, from the top, and there is no refresh", async () => {
  await draw(listed())
  const add = document.querySelector<HTMLButtonElement>("[data-new]")
  const list = document.querySelector<HTMLElement>("[data-list]")
  expect(add, "no way to start a conversation").not.toBeNull()
  expect(add?.getBoundingClientRect().bottom ?? 0, "it is not at the top").toBeLessThanOrEqual(
    list?.getBoundingClientRect().top ?? 0,
  )
  add?.click()
  expect(said().at(-1)).toEqual({ kind: "new" })
  expect(document.querySelector("[data-refresh]")).toBeNull()
})

/**
 * A panel a person opened is one they can put down without knowing a key.
 * Escape works too, but a surface whose only exit is unhinted is one that
 * traps whoever opened it.
 */
test("the panel can be closed by the control it draws, not only by escape", async () => {
  await draw(listed())
  const close = document.querySelector<HTMLButtonElement>("[data-close]")
  expect(close, "the panel draws no way to close itself").not.toBeNull()
  close?.click()
  expect(said().at(-1)).toEqual({ kind: "close" })
})

test("escape closes the panel, and a held escape is not a second press", async () => {
  await draw(listed())
  const before = said().length
  escape()
  expect(said().at(-1)).toEqual({ kind: "close" })
  escape(true)
  expect(said()).toHaveLength(before + 1)
})

/**
 * A bound a person cannot see reads as the agent having forgotten their
 * older work, so the panel offers a way to see the rest — and offers
 * nothing when there is no more.
 */
test("a_list_cut_short_offers_more", async () => {
  await draw(listed())
  expect(document.querySelector("[data-more]"), "nothing was left out").toBeNull()

  await draw(listed({ listing: { state: "listed", more: true } }))
  expect(document.querySelector("[data-more]")).not.toBeNull()
})

/** Choosing to see more asks Session Manager for the next page. */
test("paging_choosing_more_posts_more", async () => {
  await draw(listed({ listing: { state: "listed", more: true } }))

  document.querySelector<HTMLButtonElement>("[data-more]")?.click()

  expect(said().at(-1)).toEqual({ kind: "more" })
})

/** Asking twice before the first page comes back would race the same
 * cursor against itself, so the control is disabled while a request is
 * outstanding. */
test("paging_more_is_disabled_while_asking", async () => {
  await draw(listed({ listing: { state: "listed", more: true }, asking: true }))

  expect(document.querySelector<HTMLButtonElement>("[data-more]")?.disabled).toBe(true)
})

/** The panel opens at its first row, never scrolled to the end. */
test("the_list_opens_at_its_first_row", async () => {
  await draw(
    listed({ rows: Array.from({ length: 40 }, (_, i) => session(`s${i}`, { title: `session ${i}` })) }),
  )
  const list = document.querySelector<HTMLElement>("[data-list]")
  expect(list?.scrollTop).toBe(0)
})

/**
 * A long title is cut at two lines rather than run past the panel's edge.
 * Checked by measuring, because the text is all there either way.
 */
test("a long title is held to the row, not run past the panel's edge", async () => {
  const longTitle = "Rectangular-apple frontend-layer missing features merge, at some length, and then some more words"
  await draw(
    listed({ rows: [session("s1", { title: longTitle.repeat(3) })] }),
  )
  const title = row(0).querySelector<HTMLElement>("[data-title]") as HTMLElement
  expect(row(0).scrollWidth, "the row overflows").toBe(row(0).clientWidth)
  expect(title.scrollHeight, "the title was not cut").toBeGreaterThan(title.clientHeight)
})

/**
 * Everything a person acts on stays inside the window with a full list. The
 * window is clamped to `--sessions-max-h`, so a list that lays itself out
 * taller than that has its bottom cut off — and the bottom is where "Show
 * more" is. Measured rather than reasoned: the column is held to the window's
 * ceiling, and the header and the control must fit inside it with the list.
 */
test("a_full_list_leaves_the_actions_inside_the_window", async () => {
  const openMany = Array.from({ length: 10 }, (_, i) => session(`o${i}`, { title: `open session number ${i}`, open: true, current: i === 0 }))
  const many = Array.from({ length: 20 }, (_, i) =>
    session(`s${i}`, {
      title: `session number ${i}`,
      cwd: "/Users/someone/Repos/srava",
      at: { kind: "agent", text: `2026-09-${String(22 - (i % 20)).padStart(2, "0")}T10:00:00Z` },
      reply: "a reply long enough to take its two lines in the row, and a little more",
    }),
  )
  await draw(listed({ listing: { state: "listed", more: true }, rows: [...openMany, ...many], refused: "no" }))

  const ceiling = Number.parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--sessions-max-h"))
  const card = document.getElementById("card") as HTMLElement
  const more = document.querySelector<HTMLElement>("[data-more]") as HTMLElement
  const list = document.querySelector<HTMLElement>("[data-list]") as HTMLElement

  expect(ceiling, "--sessions-max-h is not a length").toBeGreaterThan(0)
  expect(card.getBoundingClientRect().height, "the card is taller than its window will ever be").toBeLessThanOrEqual(
    ceiling,
  )
  expect(more.getBoundingClientRect().bottom, "Show more sits below the window's edge").toBeLessThanOrEqual(ceiling)
  expect(list.scrollHeight, "a long list does not scroll").toBeGreaterThan(list.clientHeight)
})

// No material stands behind this window (appkit.rs): the panel paints its
// own ground, rounded to the design's panel corner (`rounded-4xl`), and the window around it — where the close button stands — stays
// clear.
test("the panel paints its own rounded ground, and the window around it stays clear", async () => {
  await draw(listed())
  const card = getComputedStyle(document.querySelector("#card") as Element)
  const panel = getComputedStyle(document.querySelector("[data-panel]") as Element)
  expect(card.backgroundColor, "the window paints a ground").toBe("rgba(0, 0, 0, 0)")
  expect(panel.backgroundColor, "the panel paints none").not.toBe("rgba(0, 0, 0, 0)")
  expect(panel.borderTopLeftRadius).toBe("20px")
})

/**
 * The panel casts the design system's `shadow-xl` itself, on
 * every host, into room the window holds for it beside and below.
 */
test("the panel draws its own shadow, in room the window holds for it", async () => {
  await draw(listed())
  const panel = getComputedStyle(document.querySelector("[data-panel]") as Element)
  expect(panel.boxShadow, "the panel casts no shadow").not.toBe("none")
  const root = getComputedStyle(document.getElementById("root") as Element)
  const token = (name: string) => getComputedStyle(document.documentElement).getPropertyValue(name).trim()
  expect(root.paddingLeft).toBe(token("--shadow-side"))
  expect(root.paddingRight).toBe(token("--shadow-side"))
  expect(root.paddingBottom).toBe(token("--shadow-below"))
  expect(root.paddingTop, "the panel hangs from the window's top").toBe("0px")
})

/**
 * On Linux too: no material stands behind this page, and none is painted in
 * its place, so the window around the panel is as clear as on macOS.
 */
test("on Linux the window around the panel stays clear", async () => {
  await draw(listed())
  document.documentElement.dataset.host = "linux"
  try {
    expect(getComputedStyle(document.body).backgroundColor, "the window paints a ground").toBe("rgba(0, 0, 0, 0)")
  } finally {
    delete document.documentElement.dataset.host
  }
})

/**
 * The panel is drawn in the design's colours whatever the desktop's
 * appearance: its list in the design system's dark mode, so a light desktop
 * does not turn its words dark on its dark ground.
 */
test("the list is drawn in the design system's dark mode, whatever the desktop's", async () => {
  await draw(listed())
  const header = document.querySelector("[data-header]") as HTMLElement
  // `--sidebar` in the dark mode is `neutral/950`, #17171a; in the light
  // mode it is near-white.
  expect(getComputedStyle(header).backgroundColor).toBe("rgb(23, 23, 26)")
})

/**
 * Words that name no colour of their own ("Show more") take the ink of the
 * mode their subtree is drawn in, not the desktop's: on a light desktop the
 * desktop's ink is the dark list's own ground.
 */
test("words that name no colour read against the list's ground on either desktop", async () => {
  await draw(listed({ listing: { state: "listed", more: true } }))
  for (const scheme of ["light", "dark"] as const) {
    await onDesktop(scheme, () => {
      const more = document.querySelector("[data-more]") as HTMLElement
      const ratio = contrast(getComputedStyle(more).color, groundOf(more))
      expect(ratio, `"Show more" on a ${scheme} desktop`).toBeGreaterThanOrEqual(4.5)
    })
  }
})

/**
 * Close stands outside the panel, at its top right, as the design draws it,
 * and inside the window — a button past the window's edge could not be
 * clicked.
 */
test("the close button stands outside the panel, inside the window", async () => {
  await draw(listed())
  const close = (document.querySelector("[data-close]") as HTMLElement).getBoundingClientRect()
  const panel = (document.querySelector("[data-panel]") as HTMLElement).getBoundingClientRect()
  const card = (document.getElementById("card") as HTMLElement).getBoundingClientRect()
  expect(close.left, "the button is on the panel").toBeGreaterThan(panel.right)
  expect(close.top).toBe(panel.top)
  expect(close.right, "the button is past the window's edge").toBeLessThanOrEqual(card.right)
  const width = Number.parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--sessions-open-width"))
  expect(card.width, "the window is not as wide as Rust builds it").toBe(width)
  expect(panel.left - card.left, "the panel is not centred in the window").toBe(card.right - panel.right)
})

type Conversation = NonNullable<SessionsPanel["conversation"]>
const conversation = (over: Partial<Conversation> = {}): Conversation => ({
  id: "s1",
  title: "the first",
  agentTitle: null,
  exchanges: [
    {
      asked: "what is this image",
      blocks: [{ block: "para", spans: [{ span: "text", text: "It is a city." }] }],
      steps: "1 step",
      thinking: null,
      tools: [{ id: "t1", title: "Read the screenshot", badge: "read", status: "completed" }],
      plain: [],
      state: { state: "done" },
      mark: null,
    },
    {
      asked: "and the river?",
      blocks: [],
      steps: null,
      thinking: null,
      tools: [],
      plain: [],
      state: { state: "running" },
      mark: null,
    },
  ],
  standing: "open",
  placeholder: "Write to this session",
  note: null,
  ...over,
})
const chat = () => document.querySelector<HTMLTextAreaElement>("[data-chat]")
const type = (text: string) => {
  const field = chat()
  expect(field, "the chat field").not.toBeNull()
  const input = field as HTMLTextAreaElement
  // React reads the value through its own setter; set it the native way.
  Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")?.set?.call(input, text)
  input.dispatchEvent(new Event("input", { bubbles: true }))
  return input
}

test("an opened conversation is drawn beside the list, each question with its answer", async () => {
  await draw(listed({ conversation: conversation() }))
  expect(rows(), "the list stays").toHaveLength(2)
  const exchanges = document.querySelectorAll("[data-exchange]")
  expect(exchanges).toHaveLength(2)
  expect(exchanges[0]?.querySelector("[data-asked]")?.textContent).toBe("what is this image")
  expect(exchanges[0]?.textContent).toContain("It is a city.")
  expect(exchanges[0]?.querySelector("[data-steps-label]")?.textContent).toBe("1 step")
  await openSteps()
  expect(exchanges[0]?.querySelector("[data-tool]")?.textContent).toContain("Read the screenshot")
  expect(exchanges[1]?.querySelector("[data-steps]"), "nothing to fold, no row").toBeNull()
  expect(exchanges[1]?.querySelector("[data-running]"), "the reply still coming").not.toBeNull()
})

/**
 * A conversation makes the window taller than the list alone would be. The
 * list stands to that height, rows running to the window's edge, instead of
 * stopping at a height of its own and leaving the rest of the column empty.
 */
test("with a conversation open, the list runs to the window's edge", async () => {
  const many = Array.from({ length: 30 }, (_, i) => session(`s${i}`, { title: `session number ${i}` }))
  const long = Array.from({ length: 12 }, () => conversation().exchanges[0] as Conversation["exchanges"][number])
  await draw(listed({ rows: many, conversation: conversation({ exchanges: long }) }))
  const card = document.getElementById("card") as HTMLElement
  const column = document.querySelector<HTMLElement>("[data-list-column]") as HTMLElement
  const list = document.querySelector<HTMLElement>("[data-list]") as HTMLElement
  const ceiling = Number.parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--conversation-max-h"))

  expect(card.getBoundingClientRect().height, "the card is taller than its window").toBeLessThanOrEqual(ceiling)
  expect(column.getBoundingClientRect().height, "the list column stops short of the card").toBe(
    card.getBoundingClientRect().height,
  )
  expect(list.getBoundingClientRect().bottom, "the rows stop short of the column").toBe(
    column.getBoundingClientRect().bottom,
  )
  expect(list.scrollHeight, "a long list does not scroll").toBeGreaterThan(list.clientHeight)
})

/**
 * An open conversation is a pane inside the panel, as the design draws it:
 * the panel's own ground shows above, below and past it, a gap stands
 * between it and the list, and the window is the panel's width with no
 * close button outside it.
 */
test("an open conversation sits inside the panel, framed by the panel's own ground", async () => {
  await draw(listed({ conversation: conversation() }))
  const root = getComputedStyle(document.documentElement)
  const token = (name: string) => Number.parseFloat(root.getPropertyValue(name))
  const card = (document.getElementById("card") as HTMLElement).getBoundingClientRect()
  const panel = (document.querySelector("[data-panel]") as HTMLElement).getBoundingClientRect()
  const pane = (document.querySelector("[data-conversation]") as HTMLElement).getBoundingClientRect()
  const column = (document.querySelector("[data-list-column]") as HTMLElement).getBoundingClientRect()
  // The pane is set in the panel by `my-2 mr-2`, and from the list by `ml-1`.
  const frame = 8

  expect(card.width, "the window is not as wide as Rust builds it").toBe(token("--sessions-open-width"))
  expect(panel.width, "the panel does not fill the window").toBe(card.width)
  expect(pane.top - panel.top, "no ground above the pane").toBe(frame)
  expect(panel.bottom - pane.bottom, "no ground below the pane").toBe(frame)
  expect(panel.right - pane.right, "no ground past the pane").toBe(frame)
  expect(pane.left - column.right, "no gap between list and pane").toBe(4)
  expect(document.querySelector("[data-close]"), "a close button outside the panel").toBeNull()
})

/** Every row is the same rounded box, set in from the list's edges, so a
 * row never changes shape between resting, hovered and current; the current
 * one alone stands on its own ground, and no rule is drawn against it. */
test("every row is the same rounded box; the current one stands on its own ground, and no rule touches it", async () => {
  await draw(listed({ rows: [session("s0"), session("s1", { open: true, current: true }), session("s2")] }))
  // `rounded-md`: the design system's 6px.
  const corner = "6px"
  const list = (document.querySelector("[data-list]") as HTMLElement).getBoundingClientRect()
  for (const r of rows()) {
    expect(getComputedStyle(r).borderTopLeftRadius, "a row of another shape").toBe(corner)
    expect(r.getBoundingClientRect().left, "a row run to the list's edge").toBeGreaterThan(list.left)
    expect(r.getBoundingClientRect().width).toBe(row(1).getBoundingClientRect().width)
  }
  expect(getComputedStyle(row(1)).backgroundColor, "the current row has no ground of its own").not.toBe("rgba(0, 0, 0, 0)")
  expect(getComputedStyle(row(0)).backgroundColor, "a resting row has a ground").toBe("rgba(0, 0, 0, 0)")
  const rules = [...document.querySelectorAll<HTMLElement>("[data-list] > [aria-hidden] > div")]
  expect(rules.map((r) => getComputedStyle(r).backgroundColor === "rgba(0, 0, 0, 0)")).toEqual([true, true])
})

/** Under the pointer a row takes a ground fainter than the current row's,
 * in its own box, and the rules beside it give way. */
test("a hovered row fills its own rounded box, fainter than the current one", async () => {
  await draw(listed({ rows: [session("s0"), session("s1"), session("s2"), session("s3", { open: true, current: true })] }))
  const rules = () => [...document.querySelectorAll<HTMLElement>("[data-list] > [aria-hidden] > div")]
  const clear = (r: HTMLElement) => getComputedStyle(r).backgroundColor === "rgba(0, 0, 0, 0)"
  // Compared once the pointer's move has taken and the ground has finished
  // fading, never mid-fade: WebKit can apply a hover change a frame late,
  // and a fixed wait is outrun by a slow runner.
  const still = () => !document.getAnimations().some((a) => a instanceof CSSTransition && a.playState === "running")
  await userEvent.hover(row(1))
  await expect
    .poll(() => still() && !clear(row(1)), { message: "no ground under the pointer", timeout: 3000 })
    .toBe(true)
  expect(getComputedStyle(row(1)).backgroundColor, "a hovered row looks current").not.toBe(
    getComputedStyle(row(3)).backgroundColor,
  )
  expect(rules().map(clear), "a rule touches the hovered row").toEqual([true, true, true])
  await userEvent.unhover(row(1))
  await expect
    .poll(() => still() && clear(row(1)), { message: "the ground stayed after the pointer left", timeout: 3000 })
    .toBe(true)
  expect(rules().map(clear), "a rule stayed away after the pointer left").toEqual([false, false, true])
})

/** Send waits for words; attach is drawn, not wired, so it is no button. */
test("the composer sends only once there are words, and its attach is not a control", async () => {
  await draw(listed({ conversation: conversation() }))
  const send = document.querySelector<HTMLButtonElement>("[data-send]") as HTMLButtonElement
  expect(send.disabled, "send with nothing written").toBe(true)
  type("more")
  await expect.poll(() => send.disabled).toBe(false)
  const attach = document.querySelector<HTMLElement>("[data-attach]") as HTMLElement
  expect(attach.tagName).not.toBe("BUTTON")
  expect(attach.getAttribute("aria-hidden")).toBe("true")
})

/**
 * Opening or closing a conversation never resizes the window: a webview
 * shows its last drawing at a resized window's corner for a frame or two,
 * and the panel would jump. Closing, the pane stays drawn until the panel
 * has closed over it, and only then does the close button come back.
 */
test("a conversation opens and closes inside a window that keeps its width", async () => {
  const card = () => (document.getElementById("card") as HTMLElement).getBoundingClientRect().width
  await draw(listed())
  const closed = card()
  tell({ kind: "panel", value: listed({ conversation: conversation() }) })
  expect(card(), "opening resized the window").toBe(closed)
  await expect.poll(moving, { timeout: 3000 }).toBe(false)

  tell({ kind: "panel", value: listed() })
  expect(card(), "closing resized the window").toBe(closed)
  expect(document.querySelector("[data-conversation]"), "the pane vanished instead of closing").not.toBeNull()
  expect(document.querySelector("[data-close]"), "the close button came back mid-close").toBeNull()

  await expect.poll(moving, { timeout: 3000 }).toBe(false)
  expect(document.querySelector("[data-conversation]"), "the pane outlived its close").toBeNull()
  expect(document.querySelector("[data-close]"), "the closed panel has no close button").not.toBeNull()
})

/** A conversation opened while the last is still closing takes over at once,
 * and the panel turns back from wherever it had closed to. */
test("opening mid-close turns the panel back to the new conversation", async () => {
  await draw(listed({ conversation: conversation() }))
  tell({ kind: "panel", value: listed() })
  tell({ kind: "panel", value: listed({ conversation: conversation({ id: "s2", title: "the second" }) }) })
  expect(document.querySelector("[data-stage]")?.hasAttribute("data-closing")).toBe(false)
  await expect.poll(moving, { timeout: 3000 }).toBe(false)
  expect(document.querySelector("[data-conversation] [data-title]")?.textContent).toBe("the second")
})

test("no conversation, no column", async () => {
  await draw(listed())
  expect(document.querySelector("[data-conversation]")).toBeNull()
})

test("writing to the conversation posts the words and clears the field", async () => {
  await draw(listed({ conversation: conversation() }))
  const input = type("and one more thing")
  input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }))
  expect(said().at(-1), "named by the session it was written in").toEqual({
    kind: "ask",
    id: "s1",
    text: "and one more thing",
  })
  await new Promise((settled) => setTimeout(settled))
  expect(chat()?.value).toBe("")
})

test("a session not open cannot be written to, and says whether it is loading", async () => {
  await draw(listed({ conversation: conversation({ standing: "loading", exchanges: [], placeholder: "Opening this session…" }) }))
  expect(chat()?.disabled).toBe(true)
  expect(chat()?.placeholder).toBe("Opening this session…")
  expect(document.querySelector("[data-opening]"), "a session still loading says so").not.toBeNull()
  expect(document.querySelector("[data-closed]")).toBeNull()

  const note = "This session isn't open."
  await draw(listed({ conversation: conversation({ standing: "closed", exchanges: [], note }) }))
  expect(chat()?.disabled).toBe(true)
  expect(document.querySelector("[data-opening]"), "never opening for ever").toBeNull()
  expect(document.querySelector("[data-closed]")?.textContent).toBe(note)
})

test("closing the conversation posts unview and leaves the panel up", async () => {
  await draw(listed({ conversation: conversation() }))
  document.querySelector<HTMLButtonElement>("[data-unview]")?.click()
  expect(said().at(-1)).toEqual({ kind: "unview" })
})

test("inert markup in a conversation is text and nothing else", async () => {
  const markup = "<img src=x onerror=alert(1)>"
  await draw(
    listed({
      conversation: conversation({
        exchanges: [
          {
            asked: markup,
            blocks: [{ block: "para", spans: [{ span: "text", text: markup }] }],
            steps: markup,
            thinking: markup,
            tools: [{ id: "t", title: markup, badge: null, status: "pending" }],
            plain: [markup],
            state: { state: "stopped", why: markup },
            mark: null,
          },
        ],
      }),
    }),
  )
  const column = document.querySelector("[data-conversation]")
  await openSteps()
  expect(column?.querySelector("[data-thinking]")?.textContent).toBe(markup)
  expect(column?.querySelector("img")).toBeNull()
  expect(column?.textContent).toContain(markup)
})

test("when a row was worked in is read in the person's locale, or shown as the host worded it", async () => {
  await draw(
    listed({
      rows: [
        session("new", { title: "just started", at: { kind: "instant", ms: Date.now() - 3000 } }),
        session("s9", { title: "being answered", at: { kind: "words", text: "Now" } }),
        session("s8", { title: "odd", at: { kind: "agent", text: "last Tuesday" } }),
      ],
    }),
  )
  expect(rows().map((r) => r.querySelector("[data-updated]")?.textContent)).toEqual(["Just now", "Now", "last Tuesday"])
})

test("a peek is a handle with a chevron, not the list", async () => {
  await draw(listed({ peeking: true }))
  const handle = document.querySelector<HTMLElement>("[data-handle]")
  expect(handle, "no handle").not.toBeNull()
  expect(handle?.querySelector("svg"), "no chevron").not.toBeNull()
  expect(rows(), "the list shows through the peek").toHaveLength(0)
  const side = Number.parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--peek-handle"))
  expect(handle?.getBoundingClientRect().width).toBe(side)
  expect(handle?.getBoundingClientRect().height).toBe(side)

  await draw(listed())
  expect(document.querySelector("[data-handle]"), "opened, the handle goes").toBeNull()
  expect(rows()).toHaveLength(2)
})


/**
 * Moving through the list is not picking: picking loads a session or moves
 * where the next prompt goes, so focus alone sends nothing.
 */
test("choosing_focusing_a_row_sends_nothing", async () => {
  await draw(listed())
  const before = said().length
  row(1).focus()
  row(0).focus()
  expect(said().slice(before), "focus picked a session").toEqual([])
  row(1).click()
  expect(said().slice(before)).toEqual([{ kind: "load", id: "s2" }])
})

test("carried_the_agents_title_heads_the_conversation_beneath_the_persons_words", async () => {
  await draw(listed({ conversation: conversation({ title: "what is this image", agentTitle: "City photo" }) }))
  expect(document.querySelector("[data-conversation] [data-title]")?.textContent).toBe("what is this image")
  expect(document.querySelector("[data-agent-title]")?.textContent).toBe("City photo")
  await draw(listed({ conversation: conversation({ agentTitle: null }) }))
  expect(document.querySelector("[data-agent-title]")).toBeNull()
})

/**
 * What is written in one conversation stays with it: another session's
 * opens with an empty field, so Enter there never sends words meant for the
 * last.
 */
test("addressing_words_written_in_one_conversation_do_not_follow_into_another", async () => {
  await draw(listed({ conversation: conversation() }))
  type("meant for the first")
  await draw(listed({ conversation: conversation({ id: "s2", title: "the second" }) }))
  await expect.poll(() => chat()?.value, { message: "the draft followed" }).toBe("")
})

/** Opens every exchange's closed row, as a person would. */
async function openSteps() {
  for (const row of document.querySelectorAll<HTMLButtonElement>("[data-steps] > button")) {
    if (row.getAttribute("aria-expanded") !== "true") row.click()
  }
  await expect.poll(() => document.querySelectorAll("[data-steps] > button[aria-expanded=false]").length).toBe(0)
}

/** What the agent said beyond its words is drawn in the conversation: its
 * reasoning apart and each tool's line under one row, and as text what has
 * no drawing of its own. */
test("carried_a_conversation_draws_the_agents_reasoning_tools_and_what_has_no_drawing", async () => {
  const [first] = conversation().exchanges
  if (!first) throw new Error("the fixture has an exchange")
  await draw(
    listed({
      conversation: conversation({
        exchanges: [{ ...first, thinking: "let me look", plain: ["Plan { entries: [] }"] }],
      }),
    }),
  )
  const exchange = document.querySelector("[data-exchange]")
  await openSteps()
  expect(exchange?.querySelector("[data-thinking]")?.textContent).toBe("let me look")
  expect(exchange?.querySelector("[data-tool]")?.getAttribute("data-status")).toBe("completed")
  expect(exchange?.querySelector("[data-plain]")?.textContent).toBe("Plan { entries: [] }")
})

/** An exchange's reasoning and tool lines are under one row, closed until
 * the person opens it; the row says what Rust gave it, and the reply stays
 * in view either way. */
test("carried_an_exchanges_steps_fold_under_one_closed_row_and_the_reply_stays_out", async () => {
  const [first] = conversation().exchanges
  if (!first) throw new Error("the fixture has an exchange")
  // Another session's conversation, drawn afresh: every row starts closed.
  await draw(listed({ conversation: conversation({ id: "s2", exchanges: [{ ...first, thinking: "let me look" }] }) }))
  const exchange = document.querySelector("[data-exchange]")
  const rows = exchange?.querySelectorAll("[data-steps]")
  expect(rows).toHaveLength(1)
  expect(exchange?.querySelector("[data-steps-label]")?.textContent).toBe("1 step")
  expect(exchange?.querySelector("[data-steps] > button")?.getAttribute("aria-expanded")).toBe("false")
  expect(exchange?.querySelector("[data-thinking]")).toBeNull()
  expect(exchange?.querySelector("[data-tool]")).toBeNull()
  expect(exchange?.querySelector("[data-face=finished]")?.textContent).toContain("It is a city.")
  await openSteps()
  expect(exchange?.querySelector("[data-tool]")).not.toBeNull()
  expect(exchange?.querySelector("[data-face=finished]")?.textContent).toContain("It is a city.")
})

/** An opened row draws one line per tool call, by id, in order, and a
 * failed call reads differently. */
test("an opened rows tool lines, by id, in order; failed reads differently", async () => {
  const [first] = conversation().exchanges
  if (!first) throw new Error("the fixture has an exchange")
  const tools = [
    { id: "a", title: "first", badge: "read", status: "completed" },
    { id: "b", title: "second", badge: "run", status: "failed" },
  ]
  await draw(listed({ conversation: conversation({ id: "s2", exchanges: [{ ...first, steps: "2 steps", tools }] }) }))
  await openSteps()
  const lines = [...document.querySelectorAll<HTMLElement>("[data-tool]")]
  expect(lines).toHaveLength(2)
  expect(lines[0]?.textContent).toContain("first")
  expect(lines[1]?.textContent).toContain("second")
  expect(getComputedStyle(lines[1] as Element).color).not.toBe(getComputedStyle(lines[0] as Element).color)
})

/** A running exchange's closed row follows what the agent does now, as
 * Rust words it, redraw by redraw. */
test("a running exchanges closed row follows the current call", async () => {
  const running = (steps: string) =>
    conversation({
      exchanges: [{ asked: "and the river?", blocks: [], steps, thinking: null, tools: [], plain: [], state: { state: "running" }, mark: null }],
    })
  await draw(listed({ conversation: running("Read the map") }))
  expect(document.querySelector("[data-steps-label]")?.textContent).toBe("Read the map")
  await draw(listed({ conversation: running("Thinking") }))
  expect(document.querySelector("[data-steps-label]")?.textContent).toBe("Thinking")
})
