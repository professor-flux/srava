// The design-system guards (surface/docs/design.md): nothing a page or
// component draws escapes the design system's values.
import { existsSync, readdirSync, readFileSync } from "node:fs"
import path from "node:path"
import { describe, expect, it } from "vitest"
import { classesOf, extract, isArbitraryValue, utilityOf } from "./classes.ts"
import { APP, DESIGN, SRC, declaredClasses, geometryClasses, sourceFiles } from "./source.ts"
import { held } from "./ratchet.ts"
import { knows } from "./tailwind.ts"

const MARKERS = /^(group|peer)(\/[\w-]+)?$/

async function unknownClasses(extraCss?: string, only?: { file: string; source: string }) {
  const known = await knows(DESIGN, extraCss)
  const declared = declaredClasses(SRC)
  const files = only ? [only] : sourceFiles(SRC).map((file) => ({ file, source: readFileSync(path.join(APP, file), "utf8") }))
  const found: string[] = []
  for (const { file, source } of files) {
    for (const use of extract(file, source).uses) {
      const classes = classesOf(use.text).filter((c) => !MARKERS.test(c) && !declared.has(c))
      known(classes).forEach((ok, i) => {
        if (!ok) found.push(`${use.file}:${use.line} ${classes[i]}`)
      })
    }
  }
  return found
}

describe("G1: every class is one Tailwind knows", () => {
  it("holds across the shipped source", async () => {
    expect(await unknownClasses()).toEqual([])
  })

  it("knows the window geometry Rust shares by name", async () => {
    const known = await knows(DESIGN)
    const names = ["w-answer", "max-h-answer", "w-conversation", "w-sessions-open", "size-peek-handle",
      "px-hud-x", "left-hud-x", "py-hud-y", "h-hud-line", "leading-hud-line", "w-wave-bar", "gap-wave-gap", "pl-wave-rail", "w-consent"]
    expect(names.filter((n) => !known([n])[0])).toEqual([])
  })

  it("knows the values code owns by name", async () => {
    const known = await knows(DESIGN)
    expect(known(["duration-row-fade", "duration-wave", "line-clamp-answer-head", "line-clamp-explanation"])).toEqual([true, true, true, true])
  })

  it("names a class the theme does not have", async () => {
    const reset = "@theme inline { --spacing: initial; --spacing-*: initial; --spacing-8: 32px; }"
    const found = await unknownClasses(reset, { file: "planted.tsx", source: `<b className="h-8 h-9" />` })
    expect(found).toEqual(["planted.tsx:1 h-9"])
  })

  // The theme pages are built with refuses every default Tailwind ships in
  // a design namespace: the generated reset is whole, or one of these comes
  // back. The JSON's own values stand beside them.
  it("has none of Tailwind's own design values, only the design system's", async () => {
    const known = await knows(DESIGN)
    const tailwinds = [
      "bg-red-500", "text-white", "rounded-xs", "rounded", "shadow-inner", "text-xl", "text-shadow-md",
      "font-bold", "font-serif", "blur-sm", "backdrop-blur-md", "inset-shadow-sm", "drop-shadow-md",
    ]
    expect(tailwinds.filter((c) => known([c])[0])).toEqual([])
    const ours = ["bg-background", "text-ring-error", "rounded-md", "shadow-xl", "text-sm", "font-semibold", "font-mono", "p-2.5"]
    expect(ours.filter((c) => !known([c])[0])).toEqual([])
  })
})

const split = classesOf

/** Classes by file, read once. */
const byFile = () =>
  sourceFiles(SRC).map((file) => ({ file, ...extract(file, readFileSync(path.join(APP, file), "utf8")) }))

const LAYOUT = [
  /^(flex|inline-flex|grid|inline-grid|block|inline-block|inline|hidden|contents|isolate|truncate|sr-only)$/,
  /^flex-(row|col|wrap|nowrap|1|auto|none|initial)(-reverse)?$/,
  /^(grow|shrink)(-0)?$/, /^(basis|order)-/,
  /^(items|justify|content|self|place-items|place-content|place-self|justify-items|justify-self)-/,
  /^gap(-[xy])?-/, /^space-[xy]-/, /^[pm][trblxyse]?-/,
  /^(grid-cols|grid-rows|col|row)-/,
  /^(overflow|overscroll)(-[xy])?-/,
  /^(min|max)-[wh]-(0|full|fit|min|max|none)$/, /^[wh]-(full|fit|auto|screen|min|max)$/, /^size-full$/,
  /^line-clamp-(\d+|none)$/, /^(whitespace|break)-/, /^text-(left|center|right|start|end)$/,
  /^(static|relative|absolute|fixed|sticky)$/, /^(inset|top|right|bottom|left|start|end)(-[xy])?-/, /^z-/,
  /^(select|pointer-events|cursor|will-change)-/,
]
const GEOMETRY = geometryClasses(DESIGN)
const isLayout = (cls: string) => GEOMETRY.has(utilityOf(cls)) || LAYOUT.some((re) => re.test(utilityOf(cls)))

/** The spacings and line heights Rust shares (`shared.css`), by name. */
const SHARED = [
  ...new Set([...readFileSync(path.join(DESIGN, "shared.css"), "utf8").matchAll(/--(?:spacing|leading)-([\w-]+):/g)].map((m) => m[1] as string)),
]

/** Each shared spacing written anywhere but in one srava component, as the
 * files it is written in. */
function spreadOfShared(files: { file: string; classes: string[] }[]): string[] {
  const out: string[] = []
  for (const name of SHARED) {
    const where = files.filter((f) => f.classes.some((c) => utilityOf(c).endsWith(`-${name}`))).map((f) => f.file)
    if (where.length > 1 || where.some((file) => !file.startsWith("src/components/srava/")))
      out.push(`${name} is written in ${where.join(", ")}`)
  }
  return out
}

/** Units that are not a design value: a share of the box (`100%`), of the
 * free space (`1fr`), or of the screen's density (`2x`). */
const PROPORTIONS = new Set(["%", "fr", "x"])
/** Properties whose bare number is a length (`stroke-width: 4`). */
const TAKES_A_LENGTH = /^(stroke-width|stroke-dasharray|stroke-dashoffset|line-height|letter-spacing|word-spacing|r|rx|ry|cx|cy|x|y)$/i
const COLOUR = /#[0-9a-f]{3,8}\b|\b(rgba?|hsla?|hwb|lab|lch|oklab|oklch|color|color-mix)\(/i

/** The declarations a stylesheet writes a value in by hand — a length, an
 * angle, a time or a colour — each as the line it starts on and the
 * declaration, read whole: across lines, with or without its `;`. */
const handWritten = (css: string): string[] => {
  const text = css.replace(/\/\*[\s\S]*?\*\//g, (c) => c.replace(/[^\n]/g, ""))
  const found: string[] = []
  for (const m of text.matchAll(/([^;{}]*)([;{}]|$)/g)) {
    const body = m[1] ?? ""
    const colon = body.indexOf(":")
    // Before `{` is a selector (`#ink`, `a:hover`), never a value.
    if (m[2] === "{" || colon < 0) continue
    const property = body.slice(0, colon).trim()
    const value = body.slice(colon + 1).replace(/!important/i, "").replace(/\s+/g, " ").trim()
    const numbers = [...value.matchAll(/(?<![\w.-])-?(?:\d+\.?\d*|\.\d+)([a-z]+|%)?/gi)]
    const measured = numbers.some(([number, unit]) =>
      unit ? !PROPORTIONS.has(unit.toLowerCase()) : TAKES_A_LENGTH.test(property) && Number.parseFloat(number) !== 0,
    )
    if (!measured && !COLOUR.test(value)) continue
    const at = (m.index ?? 0) + (body.length - body.trimStart().length)
    found.push(`${text.slice(0, at).split("\n").length} ${property}: ${value}`)
  }
  return found
}

describe("G2: no hand-written value", () => {
  it("tells a hand-written stylesheet value from a theme variable", () => {
    const written = [
      "stroke-width: 4;", "stroke-width: 4 !important;", "height: 100vh;", "height: 100dvh;", "font-size: 12pt;",
      "width: 1cm;", "width: 2in;", "width: 3mm;", "width: 10cqw;", "line-height: 2lh;", "rotate: 45deg;", "rotate: 1rad;",
      "stroke-dasharray: 4 2;", "r: 3;", "color: lab(50% 0 0);", "background: color-mix(in srgb, red, blue);",
      "width: 3px;", "color: #fff;",
    ]
    for (const decl of written) expect(handWritten(`.x { ${decl} }`), decl).toHaveLength(1)
    expect(handWritten(".x { stroke-width: 4 }"), "a last declaration with no semicolon").toHaveLength(1)
    expect(handWritten(".x {\n  transition:\n    height\n    80ms;\n}"), "a declaration across lines").toEqual(["2 transition: height 80ms"])
    const named = [
      "stroke-width: var(--spacing);", "width: 100%;", "grid-template-columns: 1fr 2fr;",
      "transition: height calc(var(--t) * 0.8) ease-out;", "--a-4px: var(--b);", "opacity: 1;", "inset: 0;",
      "line-height: var(--x);", "z-index: 2;", "font-weight: 600;",
    ]
    for (const decl of named) expect(handWritten(`.x { ${decl} }`), decl).toEqual([])
    expect(handWritten("#cafe, #bead:hover { opacity: 1; }"), "an id is not a colour").toEqual([])
  })

  it("holds, but for the ratchet", () => {
    const v = new Map<string, string[]>()
    for (const f of byFile())
      for (const u of f.uses) for (const c of split(u.text)) if (isArbitraryValue(c)) v.set(f.file, [...(v.get(f.file) ?? []), `${u.line} ${c}`])
    expect(held("G2", v)).toEqual([])
  })

  // A page's stylesheet holds what no class can say (the overlay's trail,
  // `#root`); every value in it is a theme variable.
  it("holds in every page's stylesheet: no length, time or colour written by hand", () => {
    const found: string[] = []
    const walk = (dir: string) => {
      for (const entry of readdirSync(dir, { withFileTypes: true })) {
        const full = path.join(dir, entry.name)
        if (entry.isDirectory()) walk(full)
        else if (entry.name.endsWith(".css")) {
          const css = readFileSync(full, "utf8").replace(/\/\*[\s\S]*?\*\//g, (c) => c.replace(/[^\n]/g, ""))
          for (const at of handWritten(css)) found.push(`${path.relative(APP, full)}:${at}`)
        }
      }
    }
    walk(path.join(SRC, "surfaces"))
    expect(found).toEqual([])
  })
})

describe("G3: no class built from pieces", () => {
  it("holds, but for the ratchet", () => {
    const v = new Map<string, string[]>()
    for (const f of byFile()) if (f.dynamic.length) v.set(f.file, f.dynamic.map((d) => `${d.line} ${d.snippet}`))
    expect(held("G3", v)).toEqual([])
  })
})

describe("G4: a page writes layout only", () => {
  it("holds, but for the ratchet", () => {
    const v = new Map<string, string[]>()
    for (const f of byFile().filter((f) => f.file.startsWith("src/surfaces/")))
      for (const u of f.uses) for (const c of split(u.text)) if (!isLayout(c)) v.set(f.file, [...(v.get(f.file) ?? []), `${u.line} ${c}`])
    expect(held("G4", v)).toEqual([])
  })
  it("tells layout from looks", () => {
    expect(["flex", "gap-2", "min-h-0", "md:flex-col", "line-clamp-2", "w-answer", "max-h-answer", "size-peek-handle", "will-change-transform", "w-wave-bar", "h-hud-line", "w-consent"].every(isLayout)).toBe(true)
    expect(["bg-overlay-bg", "rounded-2xl", "text-sm", "shadow-lg", "h-8", "w-65", "leading-hud-line"].some(isLayout)).toBe(false)
  })

  // Rust's spacings and line heights are one window part's lengths, off the
  // design system's grid (`hud-x` is 22px): each is written by the one srava
  // component that draws that part, and nowhere else.
  it("writes a spacing Rust shares only in the one component that draws it", () => {
    expect(spreadOfShared([{ file: "src/components/srava/hud.tsx", classes: ["px-hud-x"] }, { file: "src/components/srava/pane.tsx", classes: ["p-hud-x"] }])).toEqual([
      "hud-x is written in src/components/srava/hud.tsx, src/components/srava/pane.tsx",
    ])
    expect(spreadOfShared([{ file: "src/surfaces/consent/Consent.tsx", classes: ["md:gap-wave-gap"] }])).toEqual([
      "wave-gap is written in src/surfaces/consent/Consent.tsx",
    ])
    expect(spreadOfShared(byFile().map((f) => ({ file: f.file, classes: f.uses.flatMap((u) => split(u.text)) })))).toEqual([])
  })
})

describe("G5: every component has a story", () => {
  it("holds, but for the ratchet", () => {
    const v = new Map<string, string[]>()
    for (const file of sourceFiles(SRC).filter((f) => f.startsWith("src/components/") && f.endsWith(".tsx")))
      if (!existsSync(path.join(APP, file.replace(/\.tsx$/, ".stories.tsx")))) v.set(file, ["no story"])
    expect(held("G5", v)).toEqual([])
  })
})

/** Folders that have left the ratchet, or never were on it: none returns. */
const HELD_WHOLE = ["src/components/srava/", "src/surfaces/"]

describe("the ratchet", () => {
  it("never lists a folder held whole", () => {
    const listed = JSON.parse(readFileSync(path.join(DESIGN, "ratchet.json"), "utf8")) as Record<string, string[]>
    const back = Object.values(listed).flat().filter((file) => HELD_WHOLE.some((folder) => file.startsWith(folder)))
    expect(back).toEqual([])
  })
  it("refuses a new offender and a clean file left listed", () => {
    const v = new Map([["src/new.tsx", ["1 p-[3px]"]]])
    expect(held("G2", v, { G2: ["src/clean.tsx"] })).toEqual([
      "src/new.tsx breaks G2: 1 p-[3px]",
      "src/clean.tsx is clean: take it off ratchet.json G2",
    ])
  })
})

/** What Tailwind keeps for stock shadcn alone: a colour faded by a modifier
 * (`bg-secondary/50`), which the JSON does not hold, and line height or
 * letter spacing by name (`leading-snug`, `tracking-tight`), which the JSON
 * has none of. Inside `components/ui/` they are shadcn's; anywhere else
 * they are values the design system never gave. */
const STOCK_ONLY = [/[a-z]\/\d+$/, /^leading-(none|tight|snug|normal|relaxed|loose)$/, /^tracking-[a-z]+$/]
const stockOnly = (cls: string) => STOCK_ONLY.some((re) => re.test(utilityOf(cls)))

describe("G7: what Tailwind keeps for stock shadcn stays in components/ui", () => {
  it("holds across srava's components and the pages", () => {
    const found: string[] = []
    for (const f of byFile().filter((f) => !f.file.startsWith("src/components/ui/")))
      for (const u of f.uses) for (const c of split(u.text)) if (stockOnly(c)) found.push(`${f.file}:${u.line} ${c}`)
    expect(found).toEqual([])
  })
  it("tells a stock-only class from a design system one", () => {
    expect(["hover:bg-secondary/50", "focus-visible:ring-ring/50", "leading-snug", "tracking-tight"].every(stockOnly)).toBe(true)
    expect(["bg-secondary", "leading-5", "ring-ring", "w-1/2", "line-clamp-2"].some(stockOnly)).toBe(false)
  })
})

/** The tool the design system is drawn in, which nothing after the JSON
 * names: the JSON is where design values come from, so a name past it is
 * a second source in waiting. Spelt in pieces so this file passes itself. */
const T = ["fig", "ma"].join("")
const TOOL = new RegExp(T, "i")
/** Where the guard reads: all of Surface but the JSON and its build output. */
const SURFACE = path.resolve(APP, "..")
/** Build output and installed packages: not Surface's own. */
const UNWALKED = new Set(["node_modules", "dist", "storybook-static", ".vitest", "target"])
/** The same tool as an app a person's conversations come from, in the
 * rail: allowed by the whole line, so nothing else on it passes. */
const APP_LINES = [`import ${T} from "@/design/logos/${T}.svg"`, `{ name: "${T[0]?.toUpperCase()}${T.slice(1)}", logo: ${T} },`]
const UNREAD = new RegExp(`(^app/src/design/design-system\\.json|^app/src/design/logos/${T}\\.svg|\\.woff2|\\.png|/__looks__/)`)

function namesOfTheTool(files: { file: string; source: string }[]): string[] {
  const found: string[] = []
  for (const { file, source } of files)
    source.split("\n").forEach((line, i) => {
      if (TOOL.test(line) && !APP_LINES.includes(line.trim())) found.push(`${file}:${i + 1}`)
    })
  return found
}

function surfaceFiles(): { file: string; source: string }[] {
  const out: { file: string; source: string }[] = []
  const walk = (dir: string) => {
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      const full = path.join(dir, entry.name)
      const rel = path.relative(SURFACE, full).split(path.sep).join("/")
      if (entry.isDirectory()) {
        if (!UNWALKED.has(entry.name)) walk(full)
      } else if (!UNREAD.test(rel)) out.push({ file: rel, source: readFileSync(full, "utf8") })
    }
  }
  walk(SURFACE)
  return out
}

describe("G6: nothing after the design system names the tool it is drawn in", () => {
  it("holds across Surface", () => {
    expect(namesOfTheTool(surfaceFiles())).toEqual([])
  })
  it("finds the name in a comment, and passes the rail's app", () => {
    const planted = [
      { file: "a.tsx", source: `// as ${["Fig", "ma"].join("")}'s Row draws it\nconst x = 1` },
      { file: "rail.tsx", source: APP_LINES.map((l) => `  ${l}`).join("\n") },
    ]
    expect(namesOfTheTool(planted)).toEqual(["a.tsx:1"])
  })
})
