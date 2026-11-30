import { playwright } from "@vitest/browser-playwright"
import { defineConfig, mergeConfig } from "vitest/config"
import type { BrowserCommand } from "vitest/node"
import vite from "./vite.config.ts"

/** Sets the desktop's appearance a page sees (`src/test/scheme.ts`). */
const scheme: BrowserCommand<["light" | "dark"]> = async ({ page }, colorScheme) => {
  await page.emulateMedia({ colorScheme })
}

// Two projects: the pages, drawn in a real browser, and the guards, which
// read the source in Node and ask Tailwind's own compiler about it.
export default mergeConfig(
  vite,
  defineConfig({
    test: {
      projects: [
        {
          extends: true,
          test: {
            name: "pages",
            include: ["src/**/*.test.{ts,tsx}"],
            setupFiles: ["src/test/freeze.ts"],
            browser: {
              enabled: true,
              headless: true,
              provider: playwright(),
              commands: { scheme },
              instances: [{ browser: (process.env.SRAVA_BROWSER as "webkit" | "chromium") ?? "webkit" }],
            },
          },
        },
        {
          extends: true,
          test: { name: "guards", include: ["guards/**/*.test.ts"], environment: "node" },
        },
      ],
    },
  }),
)
