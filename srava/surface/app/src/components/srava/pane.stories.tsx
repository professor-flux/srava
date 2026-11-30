import type { Meta, StoryObj } from "@storybook/react-vite"
import { X } from "lucide-react"
import { IconButton } from "./icon-button"
import { Pane, PaneBody, PaneHeader, PaneSubtitle, PaneTitle } from "./pane"

const meta: Meta<typeof Pane> = { component: Pane, args: { className: "h-80 w-conversation" } }
export default meta
type Story = StoryObj<typeof Pane>

const drawn = (subtitle: string | null) => (
  <Pane className="h-80 w-conversation">
    <PaneHeader>
      <div className="flex min-w-0 flex-1 flex-col gap-0.5">
        <PaneTitle>Font identification</PaneTitle>
        {subtitle && <PaneSubtitle>{subtitle}</PaneSubtitle>}
      </div>
      <IconButton glyph={X} aria-label="Close conversation" />
    </PaneHeader>
    <PaneBody>
      <p>Done. The overlay now fades in and sits lower.</p>
    </PaneBody>
  </Pane>
)

export const Titled: Story = { render: () => drawn("Overlay polish") }
export const OneTitle: Story = { render: () => drawn(null) }
