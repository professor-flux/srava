import type { Meta, StoryObj } from "@storybook/react-vite"
import type { SessionsPanel } from "@/bindings"
import { Sessions } from "./Sessions"

const meta: Meta<typeof Sessions> = {
  component: Sessions,
  args: {
    onChoose: () => {},
    onLoad: () => {},
    onNew: () => {},
    onMore: () => {},
    onClose: () => {},
    onAsk: () => {},
    onUnview: () => {},
  },
}
export default meta
type Story = StoryObj<typeof Sessions>
type Row = SessionsPanel["rows"][number]

const panel = (over: Partial<SessionsPanel>): SessionsPanel => ({
  listing: { state: "unasked" },
  rows: [],
  asking: false,
  refused: null,
  conversation: null,
  peeking: false,
  ...over,
})

const row = (over: Partial<Row> & Pick<Row, "id" | "title">): Row => ({
  cwd: null,
  at: null,
  open: false,
  current: false,
  reply: null,
  running: null,
  mark: null,
  ...over,
})

// The states your mock draws: one being answered, answered ones, and one
// asked over a mark.
const some: Row[] = [
  row({
    id: "s1",
    title: "Can you make the overlay more subtle so that it looks good.",
    cwd: "/Users/someone/Repos/srava",
    at: { kind: "instant", ms: Date.now() - 5 * 1000 },
    open: true,
    current: true,
    running: "This task is in progress. Its answer will show here when it is done.",
  }),
  row({
    id: "s2",
    title: "Can you add something on the line? Sorry I would really have to let it settle down until tomorrow",
    cwd: "/Users/someone/Repos/notes",
    at: { kind: "agent", text: "2026-08-20T02:00:00" },
    reply: "Full message with resting and medication line added below:",
  }),
  row({
    id: "s3",
    title: "Open a incognito and can you open youtube?",
    cwd: "/tmp",
    at: { kind: "agent", text: new Date(Date.now() - 24 * 3600 * 1000).toISOString() },
    reply: "Done - youtube in a incognito window opened.",
  }),
  row({
    id: "s4",
    title: "What is this image.",
    cwd: "/tmp",
    at: { kind: "agent", text: new Date().toISOString() },
    reply: "This is image of a city.",
    mark: "data:image/svg+xml;base64,PHN2ZyB4bWxucz0naHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmcnIHdpZHRoPSc2NCcgaGVpZ2h0PSc2NCcvPg==",
  }),
  row({ id: "s5", title: "Turn volume down", cwd: "/tmp" }),
]

const listed = { state: "listed", more: false } as const

export const Listed: Story = {
  args: { panel: panel({ listing: listed, rows: some }) },
}

/** Two sessions open, the second current. */
export const TwoOpen: Story = {
  args: {
    panel: panel({
      listing: listed,
      rows: [
        row({ id: "s9", title: "New conversation", open: true, current: true }),
        ...some.map((each) => ({ ...each, current: false })),
      ],
    }),
  },
}

/** An agent that has answered, and has none. Not a failure. */
export const NoSessions: Story = {
  args: { panel: panel({ listing: listed }) },
}

/** An agent that could not answer. Drawn as a failure, never as an empty
 * list — the two are different facts and only one is actionable. */
export const Failed: Story = {
  args: { panel: panel({ listing: { state: "failed", why: "session/list is not supported by this agent" } }) },
}

/** The agent would not do what was asked. The refusal stands over the list
 * rather than replacing it. */
export const Refused: Story = {
  args: { panel: panel({ listing: listed, rows: some, refused: "no such session" }) },
}

export const Asking: Story = {
  args: { panel: panel({ listing: listed, rows: some, asking: true }) },
}

/** The list stops growing and scrolls, from its first row. */
export const Many: Story = {
  args: {
    panel: panel({
      listing: listed,
      rows: Array.from({ length: 30 }, (_, i) => row({ id: `s${i}`, title: `session ${i}`, cwd: "/Users/someone/Repos/srava" })),
    }),
  },
}

/** The agent has more than are shown, and the panel says so rather than
 * letting a short list read as the whole of a person's work. */
export const Bounded: Story = {
  args: { panel: panel({ listing: { state: "listed", more: true }, rows: some }) },
}

/** A session picked from the list: its conversation beside it, the last
 * reply still coming, and a field to write to it. */
export const Conversing: Story = {
  args: {
    panel: panel({
      listing: listed,
      rows: some,
      conversation: {
        id: "s1",
        title: "Make the overlay subtler",
        agentTitle: "Overlay polish",
        exchanges: [
          {
            asked: "Can you make the overlay more subtle so that it looks good?",
            blocks: [
              { block: "para", spans: [{ span: "text", text: "Done. The overlay now fades in and sits lower." }] },
              { block: "list", ordered: false, items: [[{ span: "text", text: "Lighter material" }], [{ span: "text", text: "Smaller lip" }]] },
            ],
            steps: "1 step",
            thinking: "The overlay's material is too heavy; lighten it first.",
            tools: [{ id: "t1", title: "Edit overlay.css", badge: "edit", status: "completed" }],
            plain: [],
            state: { state: "done" },
            mark: null,
          },
          {
            asked: "And the corners?",
            blocks: [],
            steps: "Read overlay.css",
            thinking: null,
            tools: [{ id: "t2", title: "Read overlay.css", badge: "read", status: "in_progress" }],
            plain: [],
            state: { state: "running" },
            mark: null,
          },
        ],
        standing: "open",
        placeholder: "Write to this session",
        note: null,
      },
    }),
  },
}

/** Peeking from under the notch: the handle alone. */
export const Peeking: Story = { args: { panel: panel({ peeking: true }) } }
