// A story is drawn in the theme the pages are.
import type { Preview } from "@storybook/react-vite"
import "@/design/theme.css"

const preview: Preview = {
  parameters: {
    controls: {
      matchers: {
        color: /(background|color)$/i,
        date: /Date$/i,
      },
    },
  },
}

export default preview
