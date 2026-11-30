// A value the host sets and a component draws. `set` returns with the DOM
// drawn: a hidden window runs no animation frames, so an update that waited
// for one would never be measured (surface/docs/conventions.md, Pages).
import { useSyncExternalStore } from "react"
import { flushSync } from "react-dom"

export function store<T>(initial: T) {
  let value = initial
  const listeners = new Set<() => void>()
  return {
    get: () => value,
    set(next: T) {
      value = next
      flushSync(() => {
        for (const listener of listeners) listener()
      })
    },
    use: () =>
      useSyncExternalStore(
        (listener) => {
          listeners.add(listener)
          return () => listeners.delete(listener)
        },
        () => value,
      ),
  }
}
