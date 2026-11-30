// The settings window: what a person chooses about srava, one row per
// setting. A first cut in existing parts, to be restyled; what it must keep
// is the behaviour. Every change is applied the moment it is made, so there
// is no Save; each row says what became of its last change. Chords are
// toggles, not a recorded key press, because a webview gets no reliable key
// event for Fn.
import { type ReactNode, useState } from "react"
import type { SettingsField, SettingsOutcome, SettingsPage, SettingsValue } from "@/bindings"
import { Note, SavedNote, SectionTitle, SettingsSheet, SheetTitle } from "@/components/srava/settings-sheet"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { Input } from "@/components/ui/input"
import { Item, ItemContent, ItemDescription, ItemTitle } from "@/components/ui/item"
import { Separator } from "@/components/ui/separator"

/** The variable that holds a field for the run, where one does. */
const VARIABLE: Partial<Record<SettingsField, string>> = { agent: "SRAVA_AGENT", folder: "SRAVA_CWD" }

const FN_NOTE = "Set System Settings › Keyboard › 'Press 🌐 key to' to 'Do Nothing'"

type Handlers = {
  onSet: (value: SettingsValue) => void
  onConfirm: (value: SettingsValue) => void
  onPickFolder: () => void
}

/** The field an outcome is about. */
const fieldOf = (outcome: SettingsOutcome): SettingsField =>
  outcome.kind === "ask" ? outcome.value.field : outcome.field

export function Settings({ page, onSet, onConfirm, onPickFolder }: { page: SettingsPage } & Handlers) {
  const { settings, choices } = page
  const chords = ["speakChord", "typeChord"] as const
  const usesFn = choices.modifiers.includes("fn") && (settings.speak.includes("fn") || settings.type.includes("fn"))

  return (
    <SettingsSheet id="settings" className="flex h-full flex-col gap-3 overflow-y-auto p-5">
      <SheetTitle>Settings</SheetTitle>

      <Section title="Chords">
        {chords.map((field) => (
          <ChordRow
            key={field}
            page={page}
            field={field}
            title={field === "speakChord" ? "Speak" : "Type"}
            modifiers={field === "speakChord" ? settings.speak : settings.type}
            onSet={onSet}
          />
        ))}
        {usesFn && (
          <Note data-fn-note>{FN_NOTE}</Note>
        )}
      </Section>

      <Separator />

      <Section title="Agent">
        {/* Keyed by the agent, so a command saved elsewhere replaces what was typed. */}
        <AgentRow key={settings.agent} page={page} onSet={onSet} onConfirm={onConfirm} />
      </Section>

      <Section title="Sessions">
        <FolderRow page={page} onSet={onSet} onPickFolder={onPickFolder} />
      </Section>

      <Section title="Sound">
        <MicrophoneRow page={page} onSet={onSet} />
        <SwitchRow page={page} field="sounds" title="Sounds" on={settings.sounds} onSet={onSet} />
      </Section>

      <Section title="System">
        <SwitchRow
          page={page}
          field="launchAtLogin"
          title="Launch at login"
          on={settings.launchAtLogin}
          onSet={onSet}
        />
      </Section>
    </SettingsSheet>
  )
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="flex flex-col gap-2">
      <SectionTitle>{title}</SectionTitle>
      {children}
    </section>
  )
}

/** One setting: its name, its control, and what became of its last change. */
function Row({
  page,
  field,
  title,
  children,
}: {
  page: SettingsPage
  field: SettingsField
  title: string
  children: ReactNode
}) {
  const locked = page.fromEnv.includes(field)
  const outcome = page.outcome && fieldOf(page.outcome) === field ? page.outcome : null
  return (
    <Item variant="outline" data-row={field} data-locked={locked || undefined}>
      <ItemContent>
        <ItemTitle>{title}</ItemTitle>
        {children}
        {locked && (
          <ItemDescription data-env>Set by {VARIABLE[field] ?? "the environment"} for this run</ItemDescription>
        )}
        {outcome && <Outcome outcome={outcome} />}
      </ItemContent>
    </Item>
  )
}

/** What became of a change, as a line under the row. An `ask` is not a
 * line: it is the question its row puts to the person. */
function Outcome({ outcome }: { outcome: SettingsOutcome }) {
  switch (outcome.kind) {
    case "saved":
      return (
        <SavedNote data-outcome="saved" role="status" />
      )
    case "refused":
      return (
        <Note data-outcome="refused" role="alert" tone="alert">
          {outcome.reason}
        </Note>
      )
    case "notApplied":
      return (
        <Note data-outcome="notApplied" role="alert" tone="alert">
          Saved, but not applied: {outcome.why}
        </Note>
      )
    case "ask":
      return null
  }
}

/** A set of toggles that go together: on when in `on`. */
function ChordRow({
  page,
  field,
  title,
  modifiers,
  onSet,
}: {
  page: SettingsPage
  field: "speakChord" | "typeChord"
  title: string
  modifiers: string[]
  onSet: (value: SettingsValue) => void
}) {
  const { modifiers: offered, chordSize } = page.choices
  const [least, most] = chordSize
  const locked = page.fromEnv.includes(field)
  // The modifiers held on the page while a person changes their mind. A
  // chord too small to send is held here and sent when it is whole; a new
  // page from the host replaces the draft, so a refusal snaps back.
  const [held, setHeld] = useState<{ page: SettingsPage; set: string[] } | null>(null)
  const draft = held?.page === page ? held.set : modifiers
  return (
    <Row page={page} field={field} title={title}>
      <div data-chord={field} className="flex flex-wrap gap-2">
        {offered.map((modifier) => {
          const on = draft.includes(modifier)
          return (
            <Button
              key={modifier}
              data-modifier={modifier}
              aria-pressed={on}
              variant={on ? "default" : "outline"}
              size="sm"
              // Only a modifier past the most a chord holds cannot be added.
              disabled={locked || (!on && draft.length + 1 > most)}
              onClick={() => {
                const next = offered.filter((m) => (m === modifier ? !on : draft.includes(m)))
                setHeld({ page, set: next })
                if (next.length >= least) onSet({ field, modifiers: next })
              }}
            >
              {modifier}
            </Button>
          )
        })}
      </div>
      {draft.length < least && (
        <Note data-chord-hint>
          Pick {least} modifier{least === 1 ? "" : "s"}
        </Note>
      )}
    </Row>
  )
}

const PRESETS = ["claude", "codex"]

function AgentRow({
  page,
  onSet,
  onConfirm,
}: {
  page: SettingsPage
  onSet: (value: SettingsValue) => void
  onConfirm: (value: SettingsValue) => void
}) {
  const { agent } = page.settings
  const locked = page.fromEnv.includes("agent")
  const preset = PRESETS.includes(agent)
  const [choosingCustom, setChoosingCustom] = useState(false)
  const [command, setCommand] = useState(preset ? "" : agent)
  // A blank command is not sent: the host reads it as Claude, which would
  // switch the agent the person did not choose.
  const [blank, setBlank] = useState(false)
  // The question stands until it is answered or the page changes under it.
  const [declined, setDeclined] = useState<SettingsOutcome | null>(null)
  const ask = page.outcome?.kind === "ask" && page.outcome !== declined ? page.outcome : null
  const custom = choosingCustom || !preset

  return (
    <Row page={page} field="agent" title="Agent">
      <div data-agent className="flex flex-wrap gap-2">
        {PRESETS.map((name) => (
          <Button
            key={name}
            data-agent-choice={name}
            aria-pressed={agent === name && !choosingCustom}
            variant={agent === name && !choosingCustom ? "default" : "outline"}
            size="sm"
            disabled={locked}
            onClick={() => {
              setChoosingCustom(false)
              onSet({ field: "agent", name })
            }}
          >
            {name === "claude" ? "Claude" : "Codex"}
          </Button>
        ))}
        <Button
          data-agent-choice="custom"
          aria-pressed={custom}
          variant={custom ? "default" : "outline"}
          size="sm"
          disabled={locked}
          onClick={() => setChoosingCustom(true)}
        >
          Custom
        </Button>
      </div>
      {custom && (
        <Input
          data-agent-command
          aria-label="Agent command"
          placeholder="A command that speaks ACP on its standard streams"
          value={command}
          disabled={locked}
          onChange={(event) => {
            setBlank(false)
            setCommand(event.target.value)
          }}
          onKeyDown={(event) => {
            if (event.key !== "Enter") return
            if (command.trim() === "") setBlank(true)
            else onSet({ field: "agent", name: command })
          }}
        />
      )}
      {custom && blank && (
        <Note data-command-hint role="alert" tone="alert">
          The agent command is empty
        </Note>
      )}
      {ask && (
        <Note as="div" tone="plain" data-ask className="flex flex-wrap items-center gap-2">
          <span>{ask.ends === 1 ? "Switching ends 1 open session" : `Switching ends ${ask.ends} open sessions`}</span>
          <Button data-switch size="xs" onClick={() => onConfirm(ask.value)}>
            Switch
          </Button>
          <Button data-cancel size="xs" variant="outline" onClick={() => setDeclined(page.outcome)}>
            Cancel
          </Button>
        </Note>
      )}
    </Row>
  )
}

function FolderRow({
  page,
  onSet,
  onPickFolder,
}: {
  page: SettingsPage
  onSet: (value: SettingsValue) => void
  onPickFolder: () => void
}) {
  const { folder } = page.settings
  const locked = page.fromEnv.includes("folder")
  return (
    <Row page={page} field="folder" title="Folder for new sessions">
      <Note data-folder tone="plain" className="break-all">
        {folder ?? <Note as="span">No folder chosen</Note>}
      </Note>
      <div className="flex gap-2">
        <Button data-choose size="sm" variant="outline" disabled={locked} onClick={onPickFolder}>
          Choose…
        </Button>
        {folder && (
          <Button
            data-clear
            size="sm"
            variant="outline"
            disabled={locked}
            onClick={() => onSet({ field: "folder", path: null })}
          >
            Clear
          </Button>
        )}
      </div>
    </Row>
  )
}

function MicrophoneRow({ page, onSet }: { page: SettingsPage; onSet: (value: SettingsValue) => void }) {
  const saved = page.settings.microphone
  return (
    <Row page={page} field="microphone" title="Microphone">
      <div data-microphones className="flex flex-wrap gap-2">
        <Button
          data-microphone="default"
          aria-pressed={saved === null}
          variant={saved === null ? "default" : "outline"}
          size="sm"
          onClick={() => onSet({ field: "microphone", microphone: null })}
        >
          System default
        </Button>
        {page.choices.microphones.map((mic) => {
          const chosen = saved?.id === mic.id
          return (
            <Button
              key={mic.id}
              data-microphone={mic.id}
              aria-pressed={chosen}
              variant={chosen ? "default" : "outline"}
              size="sm"
              onClick={() => onSet({ field: "microphone", microphone: { id: mic.id, name: mic.name } })}
            >
              {mic.name}
              {mic.missing && <Badge variant="secondary">(not connected)</Badge>}
            </Button>
          )
        })}
      </div>
    </Row>
  )
}

function SwitchRow({
  page,
  field,
  title,
  on,
  onSet,
}: {
  page: SettingsPage
  field: "sounds" | "launchAtLogin"
  title: string
  on: boolean
  onSet: (value: SettingsValue) => void
}) {
  return (
    <Row page={page} field={field} title={title}>
      <div>
        <Button
          data-switch-for={field}
          aria-pressed={on}
          variant={on ? "default" : "outline"}
          size="sm"
          onClick={() => onSet({ field, on: !on })}
        >
          {on ? "On" : "Off"}
        </Button>
      </div>
    </Row>
  )
}
