// The one way the host reaches a page: it evaluates
// `window.__srava && window.__srava.receive(<json>)` in this page's own
// webview. Nothing listens for events, so no page holds a grant that could
// name another window's traffic.
//
// Installed by the page, once, frozen and not writable: nothing else on the
// page can take it over. What the host sent before the page routed it
// reached nothing; the page says `ready` once it routes, and the host sends
// the latest of each kind again.

type Receive = (told: unknown) => void

declare global {
  interface Window {
    readonly __srava?: { readonly receive: Receive }
  }
}

let route: ((told: { kind: string }) => void) | null = null

function install() {
  if (Object.hasOwn(window, "__srava")) return
  Object.defineProperty(window, "__srava", {
    value: Object.freeze({
      receive(told: unknown) {
        // Anything that is not a told value is not the host's, and is dropped.
        if (typeof told === "object" && told !== null && typeof (told as { kind?: unknown }).kind === "string") {
          route?.(told as { kind: string })
        }
      },
    }),
    writable: false,
    configurable: false,
    enumerable: false,
  })
}

/** Makes `handle` this surface's route for what the host tells it. Say
 * `ready` after this returns. */
export function receive<T extends { kind: string }>(handle: (told: T) => void) {
  install()
  route = handle as (told: { kind: string }) => void
}
