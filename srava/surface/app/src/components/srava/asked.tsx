// What the person asked, as the design's `Message` draws it: a bubble on the
// right, with what they drew over above the words.
export function Asked({ words, mark }: { words: string; mark: string | null }) {
  if (!words && !mark) return null
  return (
    <div className="flex max-w-83.5 flex-col self-end overflow-hidden rounded-xl bg-secondary text-foreground">
      {mark && <img data-mark src={mark} alt="What was marked" className="aspect-video w-full object-cover" />}
      {words && (
        <p data-asked className="px-3.5 py-2.5 text-sm leading-5 break-words whitespace-pre-wrap">
          {words}
        </p>
      )}
    </div>
  )
}
