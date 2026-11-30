// Where the guards read: the shipped source, and the classes our own
// stylesheets declare (the design system's `.ds-*` text styles).
import { readdirSync, readFileSync } from "node:fs"
import path from "node:path"

export const APP = path.resolve(import.meta.dirname, "..")
export const SRC = path.join(APP, "src")
export const DESIGN = path.join(SRC, "design")

const SKIP = /(\.test\.tsx?|\.stories\.tsx?|\.d\.ts)$|^src\/(bindings\.ts|test\/)/

/** Every shipped `.ts`/`.tsx` file under `src`, relative to `app/`. */
export function sourceFiles(srcDir: string): string[] {
  const out: string[] = []
  const walk = (dir: string) => {
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      const full = path.join(dir, entry.name)
      if (entry.isDirectory()) walk(full)
      else if (/\.tsx?$/.test(entry.name)) {
        const rel = path.relative(APP, full).split(path.sep).join("/")
        if (!SKIP.test(rel)) out.push(rel)
      }
    }
  }
  walk(srcDir)
  return out.sort()
}

/** Class selectors our own stylesheets declare. */
export function declaredClasses(srcDir: string): Set<string> {
  const out = new Set<string>()
  const walk = (dir: string) => {
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      const full = path.join(dir, entry.name)
      if (entry.isDirectory()) walk(full)
      else if (entry.name.endsWith(".css")) {
        const css = readFileSync(full, "utf8").replace(/\/\*[\s\S]*?\*\//g, "")
        for (const m of css.matchAll(/\.([a-zA-Z_][\w-]*)/g)) if (m[1]) out.add(m[1])
      }
    }
  }
  walk(srcDir)
  return out
}

/** The classes the window geometry Rust shares is named as (`w-answer`),
 *  read from the generated `shared.css`: a page may size by them (G4). */
export function geometryClasses(designDir: string): Set<string> {
  const css = readFileSync(path.join(designDir, "shared.css"), "utf8")
  // A spacing name also sizes (`w-wave-bar`); padding, gap and position
  // names are layout by G4's own patterns already. A line height is a
  // look, a component's to set, never a page's.
  const utility = { width: ["w"], "max-height": ["max-h"], size: ["size"], spacing: ["w", "h", "size"] } as const
  const out = new Set<string>()
  for (const m of css.matchAll(/--(width|max-height|size|spacing)-([\w-]+):/g)) {
    for (const u of utility[m[1] as keyof typeof utility]) out.add(`${u}-${m[2]}`)
  }
  return out
}
