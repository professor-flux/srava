import path from "node:path"
import tailwindcss from "@tailwindcss/vite"
import react from "@vitejs/plugin-react"
import { defineConfig } from "vite"

const page = (name: string) => path.resolve(import.meta.dirname, `${name}.html`)

// One page per window; the names are each surface's `SPEC.page`.
export default defineConfig({
  plugins: [react(), tailwindcss()],
  base: "./",
  clearScreen: false,
  server: { port: 5173, strictPort: true },
  resolve: { alias: { "@": path.resolve(import.meta.dirname, "src") } },
  build: {
    outDir: "dist",
    emptyOutDir: true,
    rollupOptions: {
      input: {
        listening: page("listening"),
        consent: page("consent"),
        answer: page("answer"),
        overlay: page("overlay"),
        sessions: page("sessions"),
        settings: page("settings"),
      },
    },
  },
})
