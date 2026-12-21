import { readFileSync } from "node:fs";
import {
  generateLlmsTxt,
  patchRobotsTxt,
  presetToJsonLd,
  validateLlmsTxt,
  validateMarkdownContent,
  validateRobotsTxt,
  validateSchema,
} from "@agentmarkup/vite";
import { describe, expect, it } from "vitest";
import {
  OG_IMAGE_PATH,
  SITE_DESCRIPTION,
  SITE_TITLE,
  buildAgentMarkupConfig,
  buildBaseRobotsTxt,
  buildHeadTags,
  buildSecurityTxt,
  buildSitemapXml,
  buildWebApplicationSchema,
  normalizeSiteUrl,
} from "../src/lib/seo";

const DEPLOYED_URL = "https://tudorandrei.github.io/fastscan/";

describe("SEO metadata, AgentMarkup config, and static discovery artifacts", () => {
  it("keeps title and description within search snippet length targets and aligned with index.html", () => {
    expect(SITE_TITLE.length).toBeGreaterThanOrEqual(50);
    expect(SITE_TITLE.length).toBeLessThanOrEqual(60);
    expect(SITE_DESCRIPTION.length).toBeGreaterThanOrEqual(150);
    expect(SITE_DESCRIPTION.length).toBeLessThanOrEqual(160);

    const html = readFileSync(new URL("../index.html", import.meta.url), "utf8");
    expect(html).toContain(`<title>${SITE_TITLE}</title>`);
    expect(html).toContain(`content="${SITE_DESCRIPTION}"`);
    expect(html).toContain('<meta name="robots" content="index, follow" />');
    expect(html).toContain('<meta name="color-scheme" content="light dark" />');
  });

  it("normalizes SITE_URL and rejects non-HTTP(S) values", () => {
    expect(normalizeSiteUrl(undefined)).toBeNull();
    expect(normalizeSiteUrl("   ")).toBeNull();
    expect(normalizeSiteUrl("https://tudorandrei.github.io/fastscan")).toBe(DEPLOYED_URL);
    expect(normalizeSiteUrl("https://tudorandrei.github.io/fastscan/?utm=1#top")).toBe(
      DEPLOYED_URL,
    );
    expect(normalizeSiteUrl("http://localhost:4173")).toBe("http://localhost:4173/");

    for (const bad of ["fastscan/", "javascript:alert(1)", "ftp://example.com/fastscan"]) {
      expect(() => normalizeSiteUrl(bad), bad).toThrow(/SITE_URL/);
    }
  });

  it("builds a valid schema-dts WebApplication schema and passes AgentMarkup validation", () => {
    const deployed = buildWebApplicationSchema(DEPLOYED_URL, "0.1.0");
    const jsonLd = presetToJsonLd(deployed);
    expect(jsonLd["@context"]).toBe("https://schema.org");
    expect(jsonLd["@type"]).toBe("WebApplication");
    expect(jsonLd.url).toBe(DEPLOYED_URL);
    expect(jsonLd.isAccessibleForFree).toBe(true);
    expect(jsonLd.screenshot).toMatchObject({
      "@type": "ImageObject",
      url: `${DEPLOYED_URL}${OG_IMAGE_PATH}`,
    });
    expect(validateSchema(deployed, "/")).toEqual([]);

    const local = buildWebApplicationSchema(null, "0.1.0");
    expect(local.url).toBeUndefined();
    expect(local.screenshot).toBeUndefined();
    expect(validateSchema(local, "/")).toEqual([]);
  });

  it("injects canonical, Open Graph, and Twitter tags according to SITE_URL", () => {
    const deployedTags = buildHeadTags(DEPLOYED_URL);
    expect(deployedTags).toContainEqual({
      tag: "link",
      attrs: { rel: "canonical", href: DEPLOYED_URL },
      injectTo: "head",
    });
    expect(deployedTags).toContainEqual({
      tag: "meta",
      attrs: { property: "og:url", content: DEPLOYED_URL },
      injectTo: "head",
    });
    expect(deployedTags).toContainEqual({
      tag: "meta",
      attrs: { property: "og:image", content: `${DEPLOYED_URL}${OG_IMAGE_PATH}` },
      injectTo: "head",
    });
    expect(deployedTags).toContainEqual({
      tag: "meta",
      attrs: { name: "twitter:card", content: "summary_large_image" },
      injectTo: "head",
    });

    const localTags = buildHeadTags(null);
    expect(localTags.some((tag) => tag.attrs?.rel === "canonical")).toBe(false);
    expect(localTags).toContainEqual({
      tag: "meta",
      attrs: { name: "twitter:card", content: "summary" },
      injectTo: "head",
    });
  });

  it("produces valid llms.txt, patched robots.txt, and markdown mirror via @agentmarkup/vite", () => {
    const config = buildAgentMarkupConfig(DEPLOYED_URL, "0.1.0");
    const llms = generateLlmsTxt(config);
    expect(llms).not.toBeNull();
    expect(validateLlmsTxt(llms ?? "")).toEqual([]);
    expect(llms).toContain("# fastscan");
    expect(llms).toContain(`[fastscan PWA](${DEPLOYED_URL})`);
    expect(llms).toContain(`[fastscan Overview (Markdown)](${DEPLOYED_URL}index.md)`);

    const patchedRobots = patchRobotsTxt(
      buildBaseRobotsTxt(DEPLOYED_URL),
      config.aiCrawlers ?? {},
      config.contentSignalHeaders,
    );
    expect(validateRobotsTxt(patchedRobots, config.aiCrawlers ?? {})).toEqual([]);
    expect(patchedRobots).toContain(`Sitemap: ${DEPLOYED_URL}sitemap.xml`);
    expect(patchedRobots).toContain("User-agent: GPTBot\nAllow: /");
    expect(patchedRobots).toContain("User-agent: ClaudeBot\nAllow: /");
    expect(patchedRobots).toContain("User-agent: PerplexityBot\nAllow: /");
    expect(patchedRobots).toContain("Content-Signal:");

    const localRobots = buildBaseRobotsTxt(null);
    expect(localRobots).not.toContain("Sitemap:");

    const indexMd = readFileSync(new URL("../public/index.md", import.meta.url), "utf8");
    expect(validateMarkdownContent(indexMd, "/")).toEqual([]);
  });

  it("generates a valid XML sitemap, security.txt, and Svelte 404.html entry", () => {
    const sitemap = buildSitemapXml(DEPLOYED_URL, "2026-12-21");
    expect(sitemap).toContain('<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">');
    expect(sitemap).toContain(`<loc>${DEPLOYED_URL}</loc>`);
    expect(sitemap).toContain("<lastmod>2026-12-21</lastmod>");

    const security = buildSecurityTxt(DEPLOYED_URL, "2027-12-21T00:00:00.000Z");
    expect(security).toContain(
      "Contact: https://github.com/TudorAndrei/fastscan/security/advisories/new",
    );
    expect(security).toContain("Expires: 2027-12-21T00:00:00.000Z");
    expect(security).toContain(`Canonical: ${DEPLOYED_URL}.well-known/security.txt`);

    const notFound = readFileSync(new URL("../404.html", import.meta.url), "utf8");
    expect(notFound).toContain('<meta name="robots" content="noindex" />');
    expect(notFound).toContain('src="/src/not-found.ts"');
  });
});
