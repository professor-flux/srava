import type { Meta, StoryObj } from "@storybook/react-vite"
import type { ConsentCard } from "@/bindings"
import { Consent } from "./Consent"

const meta: Meta<typeof Consent> = { component: Consent, args: { onChoose: () => {}, escape: () => {} } }
export default meta
type Story = StoryObj<typeof Consent>

const command = (text: string): ConsentCard =>
  ({
    answers: "agent",
    id: 1,
    session: "sess_7f3a",
    heading: "Claude wants to run a command",
    subject: { kind: "command", text },
    explanation: "The agent wants to publish the branch it has been working on.",
    declines: "no",
    choices: [
      { id: "once", label: "Allow once", primary: true },
      { id: "always", label: "Allow always", primary: false },
      { id: "no", label: "Reject", primary: false },
    ],
  }) as ConsentCard

export const Command: Story = { args: { card: command("git push --force-with-lease origin spike") } }
export const LongCommand: Story = {
  args: { card: command(Array.from({ length: 40 }, (_, i) => `step${i}`).join(" && ")) },
}
export const Grant: Story = {
  args: {
    card: {
      answers: "srava",
      grant: "capture",
      session: null,
      heading: "Srava needs a macOS permission",
      subject: { kind: "permission", text: "Screen Recording" },
      explanation: "So a mark can be drawn on what is on screen.",
      declines: "later",
      choices: [
        { id: "open", label: "Open Settings", primary: true },
        { id: "later", label: "Not now", primary: false },
      ],
    } as ConsentCard,
  },
}
