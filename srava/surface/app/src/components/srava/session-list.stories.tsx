import type { Meta, StoryObj } from "@storybook/react-vite"
import { Panel } from "./panel"
import { ListColumn, ListHeader, RowList, RowRule } from "./session-list"
import { SessionRow } from "./session-row"

const meta: Meta<typeof ListHeader> = {
  component: ListHeader,
  args: { title: "Conversations", asking: false, onNew: () => {} },
  decorators: [(Story) => <div data-ds-mode="dark"><Panel><Story /></Panel></div>],
}
export default meta
type Story = StoryObj<typeof ListHeader>

const row = { running: null, mark: null, lit: false }
const column = (asking: boolean, lit: boolean) => (
  <ListColumn>
    <ListHeader title="Conversations" asking={asking} onNew={() => {}} />
    <RowList>
      <SessionRow data-session {...row} when="19 mins ago" title="Font identifications" />
      <RowRule />
      <SessionRow data-session {...row} lit={lit} when="Yesterday · 12:00 PM" title="Open Chrome and Finder in split view and open youtube for me" />
      <RowRule />
      <SessionRow data-session {...row} when="20 Aug · 2:00 AM" title="Acko Health Insurance – Secondary research" />
    </RowList>
  </ListColumn>
)

export const Listed: Story = { render: () => column(false, false) }
export const Asking: Story = { render: () => column(true, false) }
export const OneLit: Story = { render: () => column(false, true) }
