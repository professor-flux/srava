// The springs the sessions panel opens and closes on: physics, not a
// duration, so a close that interrupts an opening carries on from where the
// panel is and how fast it moves. Stiffness and damping are not lengths or
// durations, so they are not tokens; the distances and the delay are.
//
// The panel's width moves on the quicker, near-critical spring: the pane is
// uncovered promptly and never overshoots past the window's edge. Its
// settling to the centre follows on a softer one, after `--pane-settle-delay`.
export const grow = { type: "spring", stiffness: 320, damping: 34, mass: 1 } as const
export const settle = { type: "spring", stiffness: 170, damping: 24, mass: 1 } as const
// The pane itself arrives with a little give, as something opening does.
export const slide = { type: "spring", stiffness: 260, damping: 22, mass: 0.9 } as const
