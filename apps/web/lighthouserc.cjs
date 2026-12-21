// Lighthouse CI: performance, accessibility, best-practices and SEO budgets for the built app.
// Lighthouse has no PWA category since v12; features/*.feature checks install and offline support.

const { chromium } = require("@playwright/test");

module.exports = {
  ci: {
    collect: {
      staticDistDir: "./dist",
      // Audit only the app entry; 404.html intentionally carries noindex for static hosts.
      url: ["http://localhost/index.html"],
      isSinglePageApplication: true,
      numberOfRuns: 3,
      // The Chromium that Playwright installs, so no system Chrome is necessary.
      chromePath: chromium.executablePath(),
    },
    assert: {
      assertions: {
        "categories:performance": ["error", { minScore: 0.9 }],
        "categories:accessibility": ["error", { minScore: 1 }],
        "categories:best-practices": ["error", { minScore: 1 }],
        "categories:seo": ["error", { minScore: 1 }],
      },
    },
    upload: {
      // Keep reports on this machine; do not send them to public storage.
      target: "filesystem",
      outputDir: "./.lighthouseci/reports",
    },
  },
};
