// The panel's rail: the srava mark, the apps a person's conversations come
// from, and settings, as the design's `Rail` draws it. Drawn, not yet wired: no
// item does anything, so none is a control a person could reach and find
// dead — nothing here is a button, and the whole rail is inert and hidden
// from the accessibility tree. Each app is its own logo, as the design
// exports it, on the design's tile.
import { CirclePlus, LayoutGrid, Settings } from "lucide-react"
import figma from "@/design/logos/figma.svg"
import gmail from "@/design/logos/gmail.svg"
import googleSheets from "@/design/logos/google-sheets.svg"
import googleSlides from "@/design/logos/google-slides.svg"
import srava from "@/design/logos/srava.svg"
import { Glyph } from "./glyph"

// The srava mark's ring is the design's border colour, which the logo file
// carries in its light value whatever mode it is drawn in; the file holds the dark
// one, the mode the rail is always drawn in.
//
// Each logo keeps its own size (the file's), centred in its tile.
const APPS = [
  { name: "Figma", logo: figma },
  { name: "Google Sheets", logo: googleSheets },
  { name: "Google Slides", logo: googleSlides },
  { name: "Gmail", logo: gmail },
]

export function Rail() {
  return (
    <div data-rail aria-hidden inert className="flex w-14 shrink-0 flex-col items-center justify-between bg-sidebar p-3">
      <img src={srava} alt="" />
      <div className="flex flex-col items-center gap-3">
        {/* Every app: the one filter shown as current. */}
        <Glyph data-app="Every app" glyph={LayoutGrid} size="md" className="rounded-md bg-secondary" />
        {APPS.map((app) => (
          <span key={app.name} data-app={app.name} className="flex size-8 items-center justify-center">
            <span className="flex size-6 items-center justify-center overflow-hidden rounded-sm bg-popover opacity-70">
              <img src={app.logo} alt="" />
            </span>
          </span>
        ))}
        <Glyph data-app="Add an app" glyph={CirclePlus} size="md" />
      </div>
      <Glyph glyph={Settings} size="md" />
    </div>
  )
}
