// Search engine, social preview, AI discovery, and static launch metadata for the web app.
// vite.config.ts injects the head tags and emits the static discovery files during builds;
// tests/seo.test.ts checks every generated artifact.

import type { ImageObject, Offer, WebApplication, WithContext } from "schema-dts";

export const SITE_NAME = "fastscan";
export const SITE_TITLE = "fastscan: Local-First Document Scanner to PDF (Offline PWA)";
export const SITE_DESCRIPTION =
  "Scan paper documents and books to searchable PDF/A in your browser. Offline, local-first PWA with edge detection and on-device OCR. Nothing leaves your device.";
export const REPOSITORY_URL = "https://github.com/TudorAndrei/fastscan";
export const SECURITY_CONTACT_URL = `${REPOSITORY_URL}/security/advisories/new`;
export const SECURITY_POLICY_URL = `${REPOSITORY_URL}/blob/main/docs/security/review-2026-12.md`;
export const DEFAULT_LOCALE = "en_US";

export const OG_IMAGE_PATH = "screenshots/screenshot-wide.png";
export const OG_IMAGE_WIDTH = 1280;
export const OG_IMAGE_HEIGHT = 800;
export const OG_IMAGE_ALT = "fastscan document library showing scanned documents on desktop";

const FEATURE_LIST: readonly string[] = [
  "Automatic document edge detection and perspective correction",
  "Curved book page flattening with optional on-device UVDoc model",
  "On-device OCR text recognition using PaddleOCR PP-OCRv5",
  "Searchable multi-page PDF and PDF/A-2b export with optional AES-256 encryption",
  "Rule-based document classification and receipt field extraction",
  "Offline-first PWA with on-device IndexedDB and OPFS storage",
  "Optional user-configured sync with WebDAV, Google Drive, or Dropbox",
];

/** User agents explicitly allowed for search and AI citation crawlers. */
const AI_CRAWLERS: readonly string[] = [
  "GPTBot",
  "ChatGPT-User",
  "PerplexityBot",
  "ClaudeBot",
  "anthropic-ai",
  "Google-Extended",
  "Bingbot",
];

export interface HeadTag {
  tag: string;
  attrs?: Record<string, string | boolean | undefined>;
  children?: string;
  injectTo?: "head" | "body" | "head-prepend" | "body-prepend";
}

/**
 * Validates and normalizes SITE_URL with a trailing slash and no query or fragment.
 * Returns null when unset or blank (local development builds). Throws on invalid URLs so a
 * misconfigured deploy fails the build instead of shipping broken canonicals or sitemaps.
 */
export function normalizeSiteUrl(value: string | undefined): string | null {
  const trimmed = value?.trim() ?? "";
  if (trimmed === "") return null;

  let url: URL;
  try {
    url = new URL(trimmed);
  } catch {
    throw new Error(`SITE_URL: "${value}" must be an absolute http(s) URL`);
  }
  if (url.protocol !== "http:" && url.protocol !== "https:") {
    throw new Error(`SITE_URL: "${value}" must use http: or https:`);
  }
  url.search = "";
  url.hash = "";
  if (!url.pathname.endsWith("/")) url.pathname = `${url.pathname}/`;
  return url.href;
}

/** Schema.org WebApplication JSON-LD typed with schema-dts. */
export function buildStructuredData(
  siteUrl: string | null,
  version: string,
): WithContext<WebApplication> {
  const offer: Offer = {
    "@type": "Offer",
    price: "0",
    priceCurrency: "USD",
  };

  const screenshot: ImageObject | undefined = siteUrl
    ? {
        "@type": "ImageObject",
        url: `${siteUrl}${OG_IMAGE_PATH}`,
        width: { "@type": "QuantitativeValue", value: OG_IMAGE_WIDTH, unitCode: "E37" },
        height: { "@type": "QuantitativeValue", value: OG_IMAGE_HEIGHT, unitCode: "E37" },
        caption: OG_IMAGE_ALT,
      }
    : undefined;

  return {
    "@context": "https://schema.org",
    "@type": "WebApplication",
    name: SITE_NAME,
    description: SITE_DESCRIPTION,
    applicationCategory: "UtilitiesApplication",
    applicationSubCategory: "Document Scanner",
    operatingSystem: "Any",
    browserRequirements: "Requires JavaScript, WebAssembly, and a modern web browser",
    softwareVersion: version,
    inLanguage: "en",
    isAccessibleForFree: true,
    license: ["https://opensource.org/license/mit", "https://opensource.org/license/apache-2-0"],
    sameAs: REPOSITORY_URL,
    offers: offer,
    featureList: [...FEATURE_LIST],
    ...(siteUrl ? { url: siteUrl } : {}),
    ...(screenshot ? { screenshot } : {}),
  };
}

/** Serializes JSON-LD safely for embedding inside a <script type="application/ld+json"> tag. */
export function serializeJsonLd(data: WithContext<WebApplication>): string {
  return JSON.stringify(data)
    .replaceAll("<", "\\u003c")
    .replaceAll(">", "\\u003e")
    .replaceAll("&", "\\u0026")
    .replaceAll("\u2028", "\\u2028")
    .replaceAll("\u2029", "\\u2029");
}

/** Head tags injected at build time: canonical, Open Graph/Twitter URLs & image, and JSON-LD. */
export function buildHeadTags(siteUrl: string | null, version: string): HeadTag[] {
  const tags: HeadTag[] = [];

  if (siteUrl) {
    const imageUrl = `${siteUrl}${OG_IMAGE_PATH}`;
    tags.push(
      { tag: "link", attrs: { rel: "canonical", href: siteUrl }, injectTo: "head" },
      { tag: "meta", attrs: { property: "og:url", content: siteUrl }, injectTo: "head" },
      { tag: "meta", attrs: { property: "og:image", content: imageUrl }, injectTo: "head" },
      { tag: "meta", attrs: { property: "og:image:type", content: "image/png" }, injectTo: "head" },
      {
        tag: "meta",
        attrs: { property: "og:image:width", content: String(OG_IMAGE_WIDTH) },
        injectTo: "head",
      },
      {
        tag: "meta",
        attrs: { property: "og:image:height", content: String(OG_IMAGE_HEIGHT) },
        injectTo: "head",
      },
      { tag: "meta", attrs: { property: "og:image:alt", content: OG_IMAGE_ALT }, injectTo: "head" },
      {
        tag: "meta",
        attrs: { name: "twitter:card", content: "summary_large_image" },
        injectTo: "head",
      },
      { tag: "meta", attrs: { name: "twitter:image", content: imageUrl }, injectTo: "head" },
      {
        tag: "meta",
        attrs: { name: "twitter:image:alt", content: OG_IMAGE_ALT },
        injectTo: "head",
      },
    );
  } else {
    tags.push({
      tag: "meta",
      attrs: { name: "twitter:card", content: "summary" },
      injectTo: "head",
    });
  }

  tags.push({
    tag: "script",
    attrs: { type: "application/ld+json" },
    children: serializeJsonLd(buildStructuredData(siteUrl, version)),
    injectTo: "head",
  });

  return tags;
}

/** Generates robots.txt allowing search engines and AI citation crawlers (RFC 9309). */
export function buildRobotsTxt(siteUrl: string | null): string {
  const sections = [
    "# Allow search engines and AI search crawlers.",
    "User-agent: *\nAllow: /",
    ...AI_CRAWLERS.map((agent) => `User-agent: ${agent}\nAllow: /`),
  ];
  if (siteUrl) sections.push(`Sitemap: ${siteUrl}sitemap.xml`);
  return `${sections.join("\n\n")}\n`;
}

function escapeXml(value: string): string {
  return value
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&apos;");
}

/** Generates a sitemaps.org 0.9 XML sitemap for the canonical app URL. */
export function buildSitemapXml(siteUrl: string, lastmod: string): string {
  return [
    '<?xml version="1.0" encoding="UTF-8"?>',
    '<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">',
    "  <url>",
    `    <loc>${escapeXml(siteUrl)}</loc>`,
    `    <lastmod>${escapeXml(lastmod)}</lastmod>`,
    "  </url>",
    "</urlset>",
    "",
  ].join("\n");
}

/** Generates /llms.txt (llmstxt.org) with concise, factual product context for AI systems. */
export function buildLlmsTxt(siteUrl: string | null): string {
  const links = [
    ...(siteUrl ? [`- [Web App](${siteUrl}): Installable offline document scanning PWA`] : []),
    `- [Source Repository](${REPOSITORY_URL}): Rust scanning engine, CLI, and Svelte 5 web app (MIT OR Apache-2.0)`,
    `- [Technical Specification](${REPOSITORY_URL}/blob/main/docs/specifications/technical-specification.md): Architecture, pipelines, storage, and performance targets`,
    `- [Decision Records](${REPOSITORY_URL}/blob/main/docs/decisions/README.md): Architecture decisions linked to source code`,
    `- [Security Review](${SECURITY_POLICY_URL}): Threat model, fuzzing results, and audit findings`,
  ];

  return [
    `# ${SITE_NAME}`,
    "",
    "> Local-first document scanning PWA powered by a Rust and WebAssembly engine. Turns photos of paper documents and book pages into flat, searchable PDFs in the browser with no backend and no cloud upload.",
    "",
    "fastscan runs entirely on the user's device. It detects page edges, corrects perspective and curved book pages, enhances contrast, recognizes text on-device with PaddleOCR PP-OCRv5, and exports multi-page PDF and PDF/A-2b documents. Everything stays in browser storage (IndexedDB and OPFS) unless the user explicitly exports, shares, or connects their own sync storage.",
    "",
    "## Key Capabilities",
    "",
    ...FEATURE_LIST.map((feature) => `- ${feature}`),
    "",
    "## Privacy and Architecture",
    "",
    "- No backend server, no user accounts, no tracking cookies, and no analytics.",
    "- Processing runs in Web Workers using multithreaded, SIMD128, or baseline WebAssembly builds.",
    "- OCR and optional UVDoc page-flattening models download on demand from the same origin and verify SHA-256 digests before use.",
    "- Optional sync connects directly from the browser to a user-owned WebDAV folder, Google Drive OAuth client, or Dropbox app.",
    "",
    "## Links",
    "",
    ...links,
    "",
  ].join("\n");
}

/** Generates /.well-known/security.txt following RFC 9116. */
export function buildSecurityTxt(siteUrl: string | null, expiresIso: string): string {
  const lines = [
    `Contact: ${SECURITY_CONTACT_URL}`,
    `Expires: ${expiresIso}`,
    "Preferred-Languages: en",
  ];
  if (siteUrl) lines.push(`Canonical: ${siteUrl}.well-known/security.txt`);
  lines.push(`Policy: ${SECURITY_POLICY_URL}`);
  return `${lines.join("\n")}\n`;
}

function escapeHtml(value: string): string {
  return value
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

/** Generates a self-contained 404.html error page for static hosts such as GitHub Pages. */
export function buildNotFoundHtml(basePath: string): string {
  const home = escapeHtml(basePath.endsWith("/") ? basePath : `${basePath}/`);
  return `<!doctype html>
<html lang="en">
  <head>
    <meta charset="UTF-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover" />
    <meta name="robots" content="noindex" />
    <meta name="color-scheme" content="light dark" />
    <link rel="icon" href="${home}favicon.ico" sizes="any" />
    <link rel="icon" href="${home}favicon-32.png" type="image/png" sizes="32x32" />
    <title>Page not found - ${SITE_NAME}</title>
    <style>
      :root {
        color-scheme: light dark;
        --bg: #f6f7f9;
        --surface: #ffffff;
        --text: #15181d;
        --muted: #5b6470;
        --border: #d9dde3;
        --accent: #2563eb;
        --accent-text: #ffffff;
      }
      @media (prefers-color-scheme: dark) {
        :root {
          --bg: #111418;
          --surface: #1a1e24;
          --text: #e9ecf0;
          --muted: #9aa4b0;
          --border: #2f3640;
          --accent: #60a5fa;
          --accent-text: #0b1220;
        }
      }
      body {
        margin: 0;
        min-height: 100dvh;
        display: grid;
        place-items: center;
        padding: 24px;
        background: var(--bg);
        color: var(--text);
        font-family: system-ui, -apple-system, "Segoe UI", Roboto, sans-serif;
      }
      main {
        max-width: 440px;
        padding: 24px;
        border: 1px solid var(--border);
        border-radius: 12px;
        background: var(--surface);
      }
      h1 {
        margin: 0 0 8px;
        font-size: 1.35rem;
      }
      p {
        margin: 0 0 16px;
        color: var(--muted);
        line-height: 1.5;
      }
      a {
        display: inline-flex;
        align-items: center;
        min-height: 44px;
        padding: 0 16px;
        border-radius: 10px;
        background: var(--accent);
        color: var(--accent-text);
        font-weight: 600;
        text-decoration: none;
      }
      a:focus-visible {
        outline: 2px solid var(--accent);
        outline-offset: 2px;
      }
    </style>
  </head>
  <body>
    <main>
      <h1>Page not found</h1>
      <p>This page does not exist. fastscan is a single-page offline document scanner.</p>
      <a href="${home}">Open fastscan</a>
    </main>
  </body>
</html>
`;
}
