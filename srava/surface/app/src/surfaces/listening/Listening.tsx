// The listening panel: one line and three bars. Every value is Rust's
// (`surfaces::listening`); this arranges srava's parts to draw them.
//
// One line, not two. It says what srava is doing until there are words, and
// then it is the words — which of the two is Rust's decision, not this
// file's: a page has no way to know whether a microphone is open.
import type { ListeningFrame } from "@/bindings"
import { Hud, LiveLine, Waveform } from "@/components/srava/hud"

export function Listening({
  frame,
  span,
}: {
  frame: ListeningFrame
  span?: (node: HTMLSpanElement | null) => void
}) {
  return (
    <Hud id="hud">
      <Waveform id="wave" bars={frame.bars} still={!frame.open} />
      <LiveLine id="line" span={span}>
        {frame.line}
      </LiveLine>
    </Hud>
  )
}
