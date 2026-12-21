import { existsSync, readFileSync } from "node:fs";
import { fileURLToPath, URL } from "node:url";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { VitePWA } from "vite-plugin-pwa";
import { loadEnv, type Plugin } from "vite";
import { defineConfig } from "vitest/config";
import { contentSecurityPolicy as buildPolicy, parseTestOrigins } from "./src/lib/csp.ts";
import {
  buildHeadTags,
  buildLlmsTxt,
  buildRobotsTxt,
  buildSecurityTxt,
  buildSitemapXml,
  normalizeSiteUrl,
} from "./src/lib/seo.ts";

// GitHub Pages serves the app under /<repo>/; set BASE_PATH there.
const base = process.env.BASE_PATH ?? "/";
// Absolute URL of the deployed app, for canonical, sitemap, Open Graph, and JSON-LD. Unset locally.
const siteUrl = normalizeSiteUrl(process.env.SITE_URL);
const packageMeta = JSON.parse(readFileSync(new URL("package.json", import.meta.url), "utf8")) as {
  version?: string;
};
const appVersion = packageMeta.version ?? "0.1.0";

// GitHub Pages cannot send response headers, so the policy is a <meta> tag.
// A <meta> policy ignores frame-ancestors and report-to; those need a header.
// Sync targets are set up by each user at run time (spec section 13.4), so connect-src allows
// any HTTPS host. VITE_SYNC_TEST_ORIGINS adds the plain-HTTP fake WebDAV server of the tests;
// only playwright.config.ts sets it, and it accepts only local origins.
const env = loadEnv("production", fileURLToPath(new URL(".", import.meta.url)), "VITE_");
const contentSecurityPolicy = buildPolicy({
  testOrigins: parseTestOrigins(env.VITE_SYNC_TEST_ORIGINS),
});

// Adds the CSP, SEO/social head tags, JSON-LD structured data, and static discovery files
// (robots.txt, sitemap.xml, llms.txt, .well-known/security.txt) to production builds.
// The dev server injects inline styles and scripts for hot reload.
function productionHead(): Plugin {
  const builtAt = new Date();
  const lastmod = builtAt.toISOString().slice(0, 10);
  const securityExpires = new Date(builtAt.getTime() + 365 * 24 * 60 * 60 * 1000).toISOString();

  return {
    name: "fastscan:production-head",
    apply: "build",
    transformIndexHtml: (html, ctx) => ({
      // Right after <meta charset>, before any element that the policy must cover.
      html: html.replace(
        /<meta charset="UTF-8" \/>/,
        (charset) =>
          `${charset}\n    <meta http-equiv="Content-Security-Policy" content="${contentSecurityPolicy}" />`,
      ),
      tags: ctx.path === "/index.html" ? buildHeadTags(siteUrl, appVersion) : [],
    }),
    generateBundle() {
      this.emitFile({
        type: "asset",
        fileName: "robots.txt",
        source: buildRobotsTxt(siteUrl),
      });
      this.emitFile({
        type: "asset",
        fileName: "llms.txt",
        source: buildLlmsTxt(siteUrl),
      });
      this.emitFile({
        type: "asset",
        fileName: ".well-known/security.txt",
        source: buildSecurityTxt(siteUrl, securityExpires),
      });
      if (siteUrl) {
        this.emitFile({
          type: "asset",
          fileName: "sitemap.xml",
          source: buildSitemapXml(siteUrl, lastmod),
        });
      }
    },
  };
}

// Bake the digest from the verified build into both the UI and worker.
// The browser never obtains its expected hash from the download server at runtime.
const uvdocDigest = new URL("public/models/uvdoc.sha256", import.meta.url);
const uvdocHash = existsSync(uvdocDigest) ? readFileSync(uvdocDigest, "utf8").trim() : null;
if (uvdocHash !== null && !/^[0-9a-f]{64}$/.test(uvdocHash))
  throw new Error("Invalid UVDoc digest");

export default defineConfig({
  base,
  define: { __UVDOC_HASH__: JSON.stringify(uvdocHash) },
  build: {
    rollupOptions: {
      input: {
        main: fileURLToPath(new URL("index.html", import.meta.url)),
        notFound: fileURLToPath(new URL("404.html", import.meta.url)),
      },
    },
  },
  resolve: {
    alias: {
      $wasm: fileURLToPath(new URL("../../packages/scanner-wasm-pkg", import.meta.url)),
      $wasmthreads: fileURLToPath(
        new URL("../../packages/scanner-wasm-threads-pkg", import.meta.url),
      ),
      $ocrwasm: fileURLToPath(new URL("../../packages/scanner-ocr-wasm-pkg", import.meta.url)),
      // The OCR model manifest; the model files themselves are not in git.
      $models: fileURLToPath(new URL("../../models", import.meta.url)),
    },
  },
  worker: { format: "es" },
  server: { fs: { allow: ["../.."] } },
  plugins: [
    svelte(),
    productionHead(),
    VitePWA({
      registerType: "autoUpdate",
      includeAssets: ["favicon.ico", "favicon-32.png", "apple-touch-icon.png"],
      manifest: {
        // Fixed app identity; it matches the start_url path that Chromium used before.
        id: base,
        name: "fastscan",
        short_name: "fastscan",
        description: "Scan paper documents to PDF. Everything stays on your device.",
        categories: ["productivity", "utilities"],
        lang: "en",
        dir: "ltr",
        theme_color: "#111418",
        background_color: "#111418",
        display: "standalone",
        orientation: "portrait",
        start_url: ".",
        scope: ".",
        icons: [
          { src: "icon-192.png", sizes: "192x192", type: "image/png" },
          { src: "icon-512.png", sizes: "512x512", type: "image/png" },
          {
            src: "icon-maskable-512.png",
            sizes: "512x512",
            type: "image/png",
            purpose: "maskable",
          },
        ],
        // Other apps can share photos to fastscan; the service worker (src/sw.ts) receives them.
        share_target: {
          action: "share-target",
          method: "POST",
          enctype: "multipart/form-data",
          params: {
            files: [{ name: "photos", accept: ["image/jpeg", "image/png", "image/webp"] }],
          },
        },
        // The installed app opens photos from the file manager (desktop Chromium).
        // These are the formats that the scanner engine decodes.
        file_handlers: [
          {
            action: "./",
            accept: {
              "image/jpeg": [".jpg", ".jpeg"],
              "image/png": [".png"],
              "image/webp": [".webp"],
            },
          },
        ],
        // Chromium shows these in the richer install dialog.
        screenshots: [
          {
            src: "screenshots/screenshot-narrow.png",
            sizes: "780x1688",
            type: "image/png",
            form_factor: "narrow",
            label: "Document library on a phone",
          },
          {
            src: "screenshots/screenshot-wide.png",
            sizes: "1280x800",
            type: "image/png",
            form_factor: "wide",
            label: "Document library on a desktop",
          },
        ],
      },
      // A custom service worker, so that it can add the cross-origin isolation headers
      // (src/sw.ts, spec 11.2). It also receives the photos that other apps share.
      strategies: "injectManifest",
      srcDir: "src",
      filename: "sw.ts",
      injectManifest: {
        globPatterns: ["**/*.{js,css,html,svg,png,wasm,webmanifest}"],
        // Only the install dialog uses the screenshots; the app does not need them offline.
        // The OCR module is cached on first use instead (src/sw.ts), so users without OCR
        // do not download it. OCR model files (models/*.onnx) live in OPFS.
        // 404.html is for static hosts and should not be precached.
        globIgnores: ["screenshots/**", "**/scanner_ocr_wasm_bg*.wasm", "404.html"],
        maximumFileSizeToCacheInBytes: 5_000_000,
      },
    }),
  ],
  test: {
    environment: "node",
    include: ["tests/**/*.test.ts"],
  },
});
