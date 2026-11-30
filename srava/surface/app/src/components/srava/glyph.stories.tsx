import type { Meta, StoryObj } from "@storybook/react-vite"
import { Paperclip, Search } from "lucide-react"
import { Glyph } from "./glyph"

const meta: Meta<typeof Glyph> = { component: Glyph, args: { glyph: Paperclip, "aria-hidden": true } }
export default meta
type Story = StoryObj<typeof Glyph>

export const Attach: Story = {}
export const HeaderSearch: Story = { args: { glyph: Search, size: "md" } }
