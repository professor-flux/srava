import type { Meta, StoryObj } from "@storybook/react-vite"
import { Listening } from "./Listening"

const meta: Meta<typeof Listening> = { component: Listening }
export default meta

// The line is one string: what srava is doing until there are words, and the
// words once there are. Which of the two is Rust's (`surfaces::listening`).
export const Open: StoryObj<typeof Listening> = {
  args: { frame: { line: "Srava is listening.", bars: [5, 12, 18], open: true } },
}
export const Hearing: StoryObj<typeof Listening> = {
  args: { frame: { line: "Hey, can you do a basic user research", bars: [3, 9, 6], open: true } },
}
export const Heard: StoryObj<typeof Listening> = {
  args: { frame: { line: "why does the panel flicker", bars: [3, 3, 3], open: false } },
}
export const Quiet: StoryObj<typeof Listening> = {
  args: { frame: { line: "Nothing said. Nothing sent.", bars: [3, 3, 3], open: false } },
}
