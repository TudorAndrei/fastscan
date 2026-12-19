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
    // `exec` makes Playwright the parent of the script, which stops the server when Playwright
    // is gone (scripts/preview-for-tests.mjs).
    command: `pnpm build && exec node scripts/preview-for-tests.mjs --port ${port} --strictPort`,
    url: `http://localhost:${port}/`,
    reuseExistingServer: false,
    // The sync feature's plain-HTTP WebDAV server (features/steps/fake-webdav.ts). Production
    // builds allow only HTTPS; this test-only setting adds the local server.
    env: { VITE_SYNC_TEST_ORIGINS: "http://127.0.0.1:4181" },
    timeout: 180_000,
  },
});
