// When a session was last worked in, as a person reads it, in the design's
// words: "Just now", "19 mins ago", "Today · 9:30 AM", "Yesterday · 12:00 PM",
// "20 Aug · 2:00 AM". The agent spells the time; when it does not read as a
// date it is shown as spelled, never dropped.
//
// Worded here, not in `screens` as a page's other text is
// (surface/docs/conventions.md, Pages): the time is in the person's locale,
// which only the page knows. The list reads it again every `--when-tick`.
// Units of time, not durations: nothing tunes them, so they are not tokens.
const MINUTE = 60 * 1000
const HOUR = 60 * MINUTE

const dayOf = (date: Date) => new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime()

export function when(spelled: string, now: Date = new Date()): string {
  const at = new Date(spelled)
  if (Number.isNaN(at.getTime())) return spelled
  const ago = now.getTime() - at.getTime()
  if (ago >= 0 && ago < MINUTE) return "Just now"
  if (ago >= 0 && ago < HOUR) {
    const minutes = Math.round(ago / MINUTE)
    return minutes === 1 ? "1 min ago" : `${minutes} mins ago`
  }
  const time = at.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" })
  const days = Math.round((dayOf(now) - dayOf(at)) / (24 * HOUR))
  if (days === 0) return `Today · ${time}`
  if (days === 1) return `Yesterday · ${time}`
  const sameYear = at.getFullYear() === now.getFullYear()
  const day = at.toLocaleDateString(undefined, sameYear ? { day: "numeric", month: "short" } : { day: "numeric", month: "short", year: "numeric" })
  return `${day} · ${time}`
}
