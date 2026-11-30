import type { Meta, StoryObj } from "@storybook/react-vite"
import { CardContent, CardHeader, CardTitle } from "@/components/ui/card"
import { BareCard, Command, Explanation, Permission } from "./consent-card"

const meta: Meta<typeof BareCard> = { component: BareCard }
export default meta

export const ACommand: StoryObj<typeof BareCard> = {
  render: () => (
    <BareCard className="w-consent">
      <CardHeader>
        <CardTitle>Claude wants to run a command</CardTitle>
      </CardHeader>
      <CardContent className="flex flex-col gap-2.5">
        <Command>{"npm publish\n".repeat(12)}</Command>
        <Explanation>The agent wants to publish the branch it has been working on.</Explanation>
      </CardContent>
    </BareCard>
  ),
}

export const APermission: StoryObj<typeof BareCard> = {
  render: () => (
    <BareCard className="w-consent">
      <CardHeader>
        <CardTitle>Srava needs permission</CardTitle>
      </CardHeader>
      <CardContent>
        <Permission>Read your calendar</Permission>
      </CardContent>
    </BareCard>
  ),
}
