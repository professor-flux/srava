// A stand-in for the host. Commands go to Tauri's own IPC mock and are
// recorded; what the host tells a page is `tell`, which does exactly what
// the host's evaluated script does (`bridge::page::script`).
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks"

export type Said = { kind: string; [field: string]: unknown }
/** `receiving`: whether the page's `receive` was installed when it posted. */
export type Posted = { cmd: string; seq: number; said: Said; receiving: boolean }

export function mockHost(): Posted[] {
  const posted: Posted[] = []
  clearMocks()
  mockIPC((cmd, args) => {
    const { seq, said } = (args ?? {}) as { seq?: number; said?: Said }
    if (said) posted.push({ cmd, seq: seq ?? -1, said, receiving: typeof window.__srava?.receive === "function" })
    return null
  })
  return posted
}

/** `window.__srava && window.__srava.receive(<json>)`, as the host sends it. */
export function tell(told: { kind: string; value?: unknown }) {
  window.__srava?.receive(JSON.parse(JSON.stringify(told)))
}

export const saidOf = (posted: Posted[]) => posted.map((p) => p.said)
export const frame = () =>
  new Promise<void>((done) => requestAnimationFrame(() => requestAnimationFrame(() => done())))
