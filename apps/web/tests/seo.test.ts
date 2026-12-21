import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import {
  OG_IMAGE_PATH,
  SITE_DESCRIPTION,
  SITE_TITLE,
  buildHeadTags,
  buildLlmsTxt,
  buildNotFoundHtml,
  buildRobotsTxt,
  buildSecurityTxt,
  buildSitemapXml,
  buildStructuredData,
  normalizeSiteUrl,
  serializeJsonLd,
} from "../src/lib/seo";

const DEPLOYED_URL = "https://tudorandrei.github.io/fastscan/";

describe("SEO metadata and static discovery artifacts", () => {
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

  it("builds valid WebApplication JSON-LD and escapes script-breaking characters", () => {
    const deployed = buildStructuredData(DEPLOYED_URL, "0.1.0");
    expect(deployed["@context"]).toBe("https://schema.org");
    expect(deployed["@type"]).toBe("WebApplication");
    expect(deployed.url).toBe(DEPLOYED_URL);
    expect(deployed.isAccessibleForFree).toBe(true);
    expect(deployed.screenshot).toMatchObject({
      "@type": "ImageObject",
      url: `${DEPLOYED_URL}${OG_IMAGE_PATH}`,
    });

    const local = buildStructuredData(null, "0.1.0");
    expect(local.url).toBeUndefined();
    expect(local.screenshot).toBeUndefined();

    const escaped = serializeJsonLd({
      ...local,
      description: "</script><script>alert(1)</script>",
    });
    expect(escaped).not.toContain("</script>");
    expect(JSON.parse(escaped)).toMatchObject({
      description: "</script><script>alert(1)</script>",
    });
  });

  it("injects canonical, Open Graph, Twitter, and JSON-LD tags according to SITE_URL", () => {
    const deployedTags = buildHeadTags(DEPLOYED_URL, "0.1.0");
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
    expect(
      deployedTags.some(
        (tag) => tag.tag === "script" && tag.attrs?.type === "application/ld+json" && tag.children,
      ),
    ).toBe(true);

    const localTags = buildHeadTags(null, "0.1.0");
    expect(localTags.some((tag) => tag.attrs?.rel === "canonical")).toBe(false);
    expect(localTags).toContainEqual({
      tag: "meta",
      attrs: { name: "twitter:card", content: "summary" },
      injectTo: "head",
    });
  });

  it("allows search and AI citation crawlers in robots.txt and references the sitemap when deployed", () => {
    const localRobots = buildRobotsTxt(null);
    for (const agent of [
      "*",
      "GPTBot",
      "ChatGPT-User",
      "PerplexityBot",
      "ClaudeBot",
      "anthropic-ai",
      "Google-Extended",
      "Bingbot",
    ]) {
      expect(localRobots).toContain(`User-agent: ${agent}\nAllow: /`);
    }
    expect(localRobots).not.toContain("Sitemap:");

    const deployedRobots = buildRobotsTxt(DEPLOYED_URL);
    expect(deployedRobots).toContain(`Sitemap: ${DEPLOYED_URL}sitemap.xml`);
  });

  it("generates a valid XML sitemap, llms.txt, security.txt, and 404.html", () => {
    const sitemap = buildSitemapXml(DEPLOYED_URL, "2026-12-21");
    expect(sitemap).toContain('<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">');
    expect(sitemap).toContain(`<loc>${DEPLOYED_URL}</loc>`);
    expect(sitemap).toContain("<lastmod>2026-12-21</lastmod>");

    const llms = buildLlmsTxt(DEPLOYED_URL);
    expect(llms).toMatch(/^# fastscan\n\n> /);
    expect(llms).toContain(`[Web App](${DEPLOYED_URL})`);
    expect(buildLlmsTxt(null)).not.toContain("[Web App](");

    const security = buildSecurityTxt(DEPLOYED_URL, "2027-12-21T00:00:00.000Z");
    expect(security).toContain(
      "Contact: https://github.com/TudorAndrei/fastscan/security/advisories/new",
    );
    expect(security).toContain("Expires: 2027-12-21T00:00:00.000Z");
    expect(security).toContain(`Canonical: ${DEPLOYED_URL}.well-known/security.txt`);

    const notFound = buildNotFoundHtml("/fastscan");
    expect(notFound).toContain('<meta name="robots" content="noindex" />');
    expect(notFound).toContain('<a href="/fastscan/">Open fastscan</a>');
  });
});
