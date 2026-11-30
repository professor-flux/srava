import type { Meta, StoryObj } from "@storybook/react-vite"
import { Hud, LiveLine, Waveform } from "./hud"

const meta: Meta<typeof Hud> = { component: Hud }
export default meta

export const Hearing: StoryObj<typeof Hud> = {
  render: () => (
    <div className="h-10 w-60">
      <Hud>
        <Waveform bars={[5, 12, 18]} still={false} />
        <LiveLine>Srava is listening.</LiveLine>
      </Hud>
    </div>
  ),
}

export const Heard: StoryObj<typeof Hud> = {
  render: () => (
    <div className="h-10 w-60">
      <Hud>
        <Waveform bars={[3, 3, 3]} still />
        <LiveLine>the beginning of a long sentence that ends with what is still said</LiveLine>
      </Hud>
    </div>
  ),
}
