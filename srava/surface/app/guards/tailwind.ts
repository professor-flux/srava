// Asks Tailwind's own design system — the one the build uses, loaded from
// `theme.css` — whether a class exists. Tailwind skips an unknown class in
// silence; this is where it is said out loud.
import { readFileSync } from "node:fs"
import path from "node:path"
import { __unstable__loadDesignSystem } from "@tailwindcss/node"

export async function knows(designDir: string, extraCss = "") {
  const css = readFileSync(path.join(designDir, "theme.css"), "utf8") + "\n" + extraCss
  const system = await __unstable__loadDesignSystem(css, { base: designDir })
  if (typeof system.candidatesToCss !== "function") {
    throw new Error("Tailwind's design-system API changed: G1 cannot ask it which classes exist")
  }
  return (classes: string[]): boolean[] => system.candidatesToCss(classes).map((css) => css !== null)
}
