import { fileURLToPath, URL } from "node:url";
import { svelte } from "@sveltejs/vite-plugin-svelte";
import { VitePWA } from "vite-plugin-pwa";
import { defineConfig } from "vitest/config";

// GitHub Pages serves the app under /<repo>/; set BASE_PATH there.
const base = process.env.BASE_PATH ?? "/";

export default defineConfig({
  base,
  resolve: {
    alias: {
      $wasm: fileURLToPath(new URL("../../packages/scanner-wasm-pkg", import.meta.url)),
    },
  },
  worker: { format: "es" },
  server: { fs: { allow: ["../.."] } },
  plugins: [
    svelte(),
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
        globIgnores: ["screenshots/**"],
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
