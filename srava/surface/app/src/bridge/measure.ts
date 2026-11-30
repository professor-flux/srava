// Tells the host a card's size: at once, after a frame, and once the fonts
// settle. The first read after a draw is always posted — a card appears on
// it; the later two only when the size moved, since every post the host
// acts on is a resize.
type Measured = { kind: "measured"; width: number; height: number }

export function measurer(card: () => HTMLElement | null, say: (said: Measured) => void) {
  let last: { width: number; height: number } | null = null
  return function measure() {
    const post = (always: boolean) => {
      const node = card()
      if (!node) return
      const { width, height } = node.getBoundingClientRect()
      if (!always && last?.width === width && last.height === height) return
      last = { width, height }
      say({ kind: "measured", width, height })
    }
    post(true)
    requestAnimationFrame(() => post(false))
    void document.fonts.ready.then(() => post(false))
  }
}
