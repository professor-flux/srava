import type { Meta, StoryObj } from "@storybook/react-vite"
import type { SettingsPage } from "@/bindings"
import { Settings } from "./Settings"

const meta: Meta<typeof Settings> = {
  component: Settings,
  args: { onSet: () => {}, onConfirm: () => {}, onPickFolder: () => {} },
}
export default meta
type Story = StoryObj<typeof Settings>

const page = (over: Partial<SettingsPage> = {}): SettingsPage => ({
  settings: {
    speak: ["fn"],
    type: ["shift", "fn"],
    agent: "claude",
    folder: null,
    microphone: null,
    sounds: true,
    launchAtLogin: false,
  },
  fromEnv: [],
  choices: { modifiers: ["ctrl", "alt", "shift", "super", "fn"], chordSize: [1, 4], microphones: [] },
  outcome: null,
  ...over,
})

export const Macos: Story = { args: { page: page() } }

export const Linux: Story = {
  args: {
    page: page({
      settings: { ...page().settings, speak: ["ctrl", "alt"], type: ["ctrl", "shift"] },
      choices: { modifiers: ["ctrl", "alt", "shift", "super"], chordSize: [2, 2], microphones: [] },
    }),
  },
}

export const Asking: Story = {
  args: { page: page({ outcome: { kind: "ask", value: { field: "agent", name: "codex" }, ends: 2 } }) },
}

export const Locked: Story = {
  args: { page: page({ fromEnv: ["agent", "folder"], settings: { ...page().settings, folder: "/work/app" } }) },
}

export const Refused: Story = {
  args: {
    page: page({ outcome: { kind: "refused", field: "folder", reason: "the folder must be an absolute path" } }),
  },
}

export const MicrophoneGone: Story = {
  args: {
    page: page({
      settings: { ...page().settings, microphone: { id: "gone", name: "Desk mic" } },
      choices: {
        modifiers: ["ctrl", "alt", "shift", "super", "fn"],
        chordSize: [1, 4],
        microphones: [
          { id: "usb", name: "USB mic", missing: false },
          { id: "gone", name: "Desk mic", missing: true },
        ],
      },
    }),
  },
}
