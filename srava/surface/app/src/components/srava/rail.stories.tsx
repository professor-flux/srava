import type { Meta, StoryObj } from "@storybook/react-vite"
import { Panel } from "./panel"
import { Rail } from "./rail"

const meta: Meta<typeof Rail> = {
  component: Rail,
  decorators: [(Story) => <div data-ds-mode="dark"><Panel><Story /></Panel></div>],
}
export default meta
type Story = StoryObj<typeof Rail>

export const Drawn: Story = {}
