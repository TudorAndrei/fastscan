import { defineConfig, devices } from "@playwright/test";
import { defineBddConfig } from "playwright-bdd";

// PWA features against the production build, served by `vite preview`.
const port = 4173;

// `bddgen` turns features/*.feature into Playwright tests in .features-gen/.
const testDir = defineBddConfig({
  features: "features/*.feature",
  steps: "features/steps/*.ts",
});

export default defineConfig({
  testDir,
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
