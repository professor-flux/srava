import type { Meta, StoryObj } from "@storybook/react-vite"
import { segment } from "./ink"
import { Overlay } from "./Overlay"

const meta: Meta<typeof Overlay> = { component: Overlay, args: { ink: () => {} } }
export default meta

// The sheet shows nothing at all: a person looks at their own live screen
// through it. Empty is what it looks like for most of a gesture.
export const Empty: StoryObj<typeof Overlay> = {}

// A trail, drawn from positions the host watched. It fades on its own, so
// this is what the first moment of a drawing looks like rather than a state
// the page holds.
export const Trail: StoryObj<typeof Overlay> = {
  args: {
    ink: (node: SVGSVGElement | null) => {
      if (!node) return
      const points = Array.from({ length: 24 }, (_, i) => ({
        x: 40 + i * 12,
        y: 80 + Math.sin(i / 3) * 30,
      }))
      for (let i = 1; i < points.length; i++) {
        const from = points[i - 1]
        const to = points[i]
        if (from && to) segment(node, from, to)
      }
    },
  },
}
