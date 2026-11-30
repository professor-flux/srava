// The sheet a mark is drawn on: transparent, and showing nothing.
//
// There is no capture here. A person draws over their own live screen
// and the pointer is watched natively, so this page's whole job is the trail
// that follows it — drawn through a ref, because no component fits it.
import "./overlay.css"

export function Overlay({ ink }: { ink: (node: SVGSVGElement | null) => void }) {
  return (
    <div className="size-full">
      <svg id="ink" ref={ink} xmlns="http://www.w3.org/2000/svg" aria-hidden="true" />
    </div>
  )
}
