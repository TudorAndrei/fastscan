import { describe, expect, it } from "vitest";
import { fold, snippet, terms } from "../src/search/text";

describe("search text folding", () => {
  it("ignores case and diacritics, also for Romanian comma-below and cedilla letters", () => {
    expect(fold("Știință")).toBe("stiinta");
    expect(fold("ŞTIINŢĂ")).toBe("stiinta");
    expect(fold("Größe Œuvre Łódź")).toBe("grosse oeuvre lodz");
  });

  it("splits text into distinct words of letters and digits", () => {
    expect(terms("Factura nr. 12/2026, factura FINALĂ")).toEqual([
      "factura",
      "nr",
      "12",
      "2026",
      "finala",
    ]);
  });
});

describe("search snippets", () => {
  const text = "Universitatea din București, Facultatea de Științe Exacte, anul 2026";

  it("marks the first word that starts with a query word, in the original spelling", () => {
    expect(snippet(text, ["stiint"])).toEqual({
      before: "Universitatea din București, Facultatea de ",
      match: "Științe",
      after: " Exacte, anul 2026",
    });
  });

  it("does not match inside a word", () => {
    expect(snippet(text, ["tiinte"])).toBeUndefined();
  });

  it("cuts long text at spaces and marks the cuts", () => {
    const long = `${"alpha ".repeat(30)}target ${"omega ".repeat(30)}`.trim();
    const cut = snippet(long, ["target"], 20);
    expect(cut?.match).toBe("target");
    expect(cut?.before.startsWith("…")).toBe(true);
    expect(cut?.after.endsWith("…")).toBe(true);
    expect(cut?.before.length).toBeLessThanOrEqual(22);
  });
});
