import { defineConfig, devices } from "@playwright/test";

// PWA checks against the production build, served by `vite preview`.
const port = 4173;

export default defineConfig({
  testDir: "e2e",
  forbidOnly: true,
  reporter: "list",
  use: {
    baseURL: `http://localhost:${port}/`,
    // The full Chromium build: the headless shell has no install support.
    ...devices["Desktop Chrome"],
    channel: "chromium",
  },
  webServer: {
    command: `pnpm build && pnpm preview --port ${port} --strictPort`,
    url: `http://localhost:${port}/`,
    reuseExistingServer: false,
    timeout: 180_000,
  },
});
