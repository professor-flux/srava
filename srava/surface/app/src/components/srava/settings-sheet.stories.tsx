import type { Meta, StoryObj } from "@storybook/react-vite"
import { Note, SavedNote, SectionTitle, SettingsSheet, SheetTitle } from "./settings-sheet"

const meta: Meta<typeof SettingsSheet> = { component: SettingsSheet }
export default meta

export const Parts: StoryObj<typeof SettingsSheet> = {
  render: () => (
    <SettingsSheet className="flex w-140 flex-col gap-3 p-5">
      <SheetTitle>Settings</SheetTitle>
      <SectionTitle>Chords</SectionTitle>
      <Note>Pick 1 modifier</Note>
      <Note tone="alert">That folder cannot be read</Note>
      <Note tone="plain">/home/a/work</Note>
      <SavedNote />
    </SettingsSheet>
  ),
}
