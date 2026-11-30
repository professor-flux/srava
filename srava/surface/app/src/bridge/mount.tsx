import type { ReactNode } from "react"
import { flushSync } from "react-dom"
import { createRoot } from "react-dom/client"
import "@/design/theme.css"

/** Mounts a surface synchronously, so what arrives next lands on a page
 * that is already drawn. */
export function mountSurface(root: HTMLElement, node: ReactNode) {
  const react = createRoot(root)
  flushSync(() => react.render(node))
}
