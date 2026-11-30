import type { Meta, StoryObj } from "@storybook/react-vite"
import { Panel } from "./panel"
import { ListColumn, RowList } from "./session-list"
import { SessionRow } from "./session-row"

const meta: Meta<typeof SessionRow> = {
  component: SessionRow,
  args: { when: "19 mins ago", title: "Font identifications", running: null, mark: null, lit: false },
  decorators: [(Story) => <div data-ds-mode="dark"><Panel><ListColumn><RowList><Story /></RowList></ListColumn></Panel></div>],
}
export default meta
type Story = StoryObj<typeof SessionRow>

export const Resting: Story = {}
export const Lit: Story = { args: { lit: true } }
export const Running: Story = { args: { when: null, running: "Reading the screen" } }
export const LongTitle: Story = { args: { title: "a title long enough to wrap onto a second line and then be clamped at the end of it" } }
