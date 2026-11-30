import type { Meta, StoryObj } from "@storybook/react-vite"
import { MessagesSquare } from "lucide-react"
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from "./empty"

const meta: Meta<typeof Empty> = { component: Empty }
export default meta
type Story = StoryObj<typeof Empty>

export const Titled: Story = {
  render: () => (
    <Empty>
      <EmptyHeader>
        <EmptyMedia variant="icon">
          <MessagesSquare />
        </EmptyMedia>
        <EmptyTitle>No conversations yet.</EmptyTitle>
        <EmptyDescription>Ask srava something and it shows up here.</EmptyDescription>
      </EmptyHeader>
    </Empty>
  ),
}
export const Line: Story = {
  render: () => (
    <Empty>
      <EmptyHeader>
        <EmptyDescription>Nothing has been asked for yet.</EmptyDescription>
      </EmptyHeader>
    </Empty>
  ),
}
