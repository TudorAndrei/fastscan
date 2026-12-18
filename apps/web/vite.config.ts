import { fileURLToPath, URL } from "node:url";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { VitePWA } from "vite-plugin-pwa";
import { loadEnv, type Plugin } from "vite";
import { defineConfig } from "vitest/config";
import { contentSecurityPolicy as buildPolicy, parseWebdavOrigins } from "./src/lib/csp.ts";

// GitHub Pages serves the app under /<repo>/; set BASE_PATH there.
const base = process.env.BASE_PATH ?? "/";
// Absolute URL of the deployed app, for the canonical link. Unset in local builds.
const siteUrl = process.env.SITE_URL;

// GitHub Pages cannot send response headers, so the policy is a <meta> tag.
// A <meta> policy ignores frame-ancestors and report-to; those need a header.
// Sync providers are build-time options (spec section 13.4); each one adds only its own hosts.
const env = loadEnv("production", fileURLToPath(new URL(".", import.meta.url)), "VITE_");
const contentSecurityPolicy = buildPolicy({
  googleDrive: Boolean(env.VITE_GOOGLE_CLIENT_ID),
  dropbox: Boolean(env.VITE_DROPBOX_CLIENT_ID),
  webdavOrigins: parseWebdavOrigins(env.VITE_WEBDAV_ORIGINS),
});

// Adds the CSP and the canonical link to the production HTML only;
// the dev server injects inline styles and scripts for hot reload.
function productionHead(): Plugin {
  return {
    name: "fastscan:production-head",
    apply: "build",
    transformIndexHtml: (html) => ({
      // Right after <meta charset>, before any element that the policy must cover.
      html: html.replace(
        /<meta charset="UTF-8" \/>/,
        (charset) =>
          `${charset}\n    <meta http-equiv="Content-Security-Policy" content="${contentSecurityPolicy}" />`,
      ),
      tags: siteUrl
        ? [{ tag: "link", attrs: { rel: "canonical", href: siteUrl }, injectTo: "head" }]
        : [],
    }),
  };
}

export default defineConfig({
  base,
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
        // Other apps can share photos to fastscan; public/share-target-sw.js receives them.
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
      workbox: {
        globPatterns: ["**/*.{js,css,html,svg,png,wasm,webmanifest}"],
        // Only the install dialog uses the screenshots; the app does not need them offline.
        // The OCR module is cached on first use instead (runtimeCaching below), so users
        // without OCR do not download it. OCR model files (models/*.onnx) live in OPFS.
        globIgnores: ["screenshots/**", "**/scanner_ocr_wasm_bg*.wasm"],
        runtimeCaching: [
          {
            urlPattern: /\/scanner_ocr_wasm_bg[^/]*\.wasm$/,
            handler: "CacheFirst",
            options: { cacheName: "fastscan-ocr-engine", expiration: { maxEntries: 2 } },
          },
        ],
        // Runs before the precache routes, so it gets the share POST first.
        importScripts: ["share-target-sw.js"],
        maximumFileSizeToCacheInBytes: 5_000_000,
      },
    }),
  ],
  test: {
    environment: "node",
    include: ["tests/**/*.test.ts"],
  },
});
