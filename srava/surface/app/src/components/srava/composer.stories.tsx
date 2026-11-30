import type { Meta, StoryObj } from "@storybook/react-vite"
import { ArrowUp, Paperclip } from "lucide-react"
import { Composer, ComposerField } from "./composer"
import { Glyph } from "./glyph"
import { IconButton } from "./icon-button"
import { Pane } from "./pane"

const meta: Meta<typeof Composer> = {
  component: Composer,
  decorators: [(Story) => <Pane className="w-conversation p-4"><Story /></Pane>],
}
export default meta
type Story = StoryObj<typeof Composer>

const drawn = (disabled: boolean) => (
  <Composer>
    <ComposerField placeholder="You can continue here as well…" disabled={disabled} />
    <Glyph aria-hidden glyph={Paperclip} />
    <IconButton glyph={ArrowUp} shape="round" aria-label="Send" disabled />
  </Composer>
)
export const Open: Story = { render: () => drawn(false) }
export const Closed: Story = { render: () => drawn(true) }
