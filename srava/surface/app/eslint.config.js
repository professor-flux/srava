// ESLint for the surfaces app: agent text is never markup and nothing is
// eval'd, plus TypeScript, React's hooks rules, Storybook's rules for
// stories, and the bridge's two: nothing listens for events, and only
// `src/bridge` reaches Tauri directly (surface/docs/conventions.md,
// Pages).
import js from "@eslint/js"
import reactHooks from "eslint-plugin-react-hooks"
import storybook from "eslint-plugin-storybook"
import globals from "globals"
import tseslint from "typescript-eslint"

const markup = "Agent text is never markup."
const listens = {
  name: "@tauri-apps/api/event",
  message: "A page is told what to draw by evaluation, never by events.",
}

export default tseslint.config(
  // Build output and generated bindings. shadcn's components in
  // `src/components/ui` are linted like the rest: the markup and event bans
  // hold there too, and as shipped they trip no other rule.
  { ignores: ["dist", "storybook-static", "src/bindings.ts"] },
  {
    files: ["**/*.{ts,tsx}"],
    extends: [js.configs.recommended, ...tseslint.configs.strict],
    languageOptions: { globals: globals.browser },
    plugins: { "react-hooks": reactHooks },
    rules: {
      ...reactHooks.configs.recommended.rules,
      eqeqeq: ["error", "always"],
      "no-eval": "error",
      "no-new-func": "error",
      "no-restricted-properties": [
        "error",
        { property: "innerHTML", message: markup },
        { property: "outerHTML", message: markup },
      ],
      "no-restricted-syntax": [
        "error",
        { selector: "CallExpression[callee.property.name='insertAdjacentHTML']", message: markup },
        { selector: "JSXAttribute[name.name='dangerouslySetInnerHTML']", message: markup },
      ],
      "@typescript-eslint/no-restricted-imports": [
        "error",
        {
          paths: [listens],
          patterns: [
            {
              group: ["@tauri-apps/*"],
              message: "Reach Tauri through src/bridge or the generated bindings.",
            },
          ],
        },
      ],
    },
  },
  {
    // The bridge and the test host are where Tauri is reached — still never
    // for events.
    files: ["src/bridge/**", "src/test/**"],
    rules: { "@typescript-eslint/no-restricted-imports": ["error", { paths: [listens] }] },
  },
  {
    // The guards read the source in Node.
    files: ["guards/**"],
    languageOptions: { globals: globals.node },
  },
  storybook.configs["flat/recommended"],
)
