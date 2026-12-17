import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { beforeAll, describe, expect, it } from "vitest";
import * as wasm from "$wasm/scanner_wasm.js";
import {
  ReceiptFormatError,
  editField,
  emptyReceipt,
  fromDraft,
  normalizeAmount,
  normalizeDecimal,
  parseReceipt,
  receiptCsv,
  receiptJson,
  toDraft,
  userField,
} from "../src/lib/receipt";
import type { OcrResult, ReceiptData, TextBlock } from "../src/lib/types";
import { ScannerCore } from "../src/workers/engine";

let core: ScannerCore;

beforeAll(() => {
  const wasmPath = fileURLToPath(
    new URL("../../../packages/scanner-wasm-pkg/scanner_wasm_bg.wasm", import.meta.url),
  );
  wasm.initSync({ module: readFileSync(wasmPath) });
  core = new ScannerCore(wasm);
});

/** A page with one detected line per entry; [left, right] puts the right text at x = 300. */
function page(rows: (string | [string, string])[]): OcrResult {
  const blocks: TextBlock[] = [];
  rows.forEach((row, index) => {
    const y = 20 + index * 34;
    for (const [text, x] of typeof row === "string"
      ? [[row, 20] as const]
      : [[row[0], 20] as const, [row[1], 300] as const]) {
      const bounds = { x, y, width: text.length * 12, height: 24 };
      blocks.push({
        text,
        bounds,
        lines: [{ text, bounds, words: [{ text, bounds, confidence: 0.95 }] }],
      });
    }
  });
  return { text: "", blocks, language: null, confidence: 0.95 };
}

const ROMANIAN = page([
  "MEGA IMAGE SRL",
  "CIF: RO 6719278",
  "BON FISCAL",
  "2,000 BUC x 4,50",
  ["PAINE ALBA", "9,00 A"],
  ["TOTAL LEI", "9,00"],
  ["TVA A 19,00%", "1,44"],
  ["NUMERAR", "10,00"],
  "DATA: 18.12.2026 ORA: 14:05",
]);

describe("classification and receipt extraction in the scanner module", () => {
  it("classifies a receipt and reads its fields", () => {
    const classification = core.classifyDocument([ROMANIAN], { width: 400, height: 1400 });
    expect(classification.documentType).toBe("receipt");
    expect(classification.confidence).toBeGreaterThan(0.5);

    const receipt = core.extractReceipt([ROMANIAN]);
    expect(receipt.merchant?.value).toBe("MEGA IMAGE SRL");
    expect(receipt.taxId?.value).toBe("RO6719278");
    expect(receipt.date?.value).toBe("2026-12-18");
    expect(receipt.currency?.value).toBe("RON");
    expect(receipt.total?.value).toBe("9.00");
    expect(receipt.paymentMethod?.value).toBe("cash");
    expect(
      receipt.items.map((i) => [i.description.value, i.quantity?.value, i.amount.value]),
    ).toEqual([["PAINE ALBA", "2", "9.00"]]);
    expect(receipt.total?.sources[0]?.bounds.x).toBe(300);
    // What the engine returns is what storage and backups accept.
    expect(parseReceipt(JSON.parse(JSON.stringify(receipt)))).toEqual(receipt);
  });

  it("names a document without text as other", () => {
    expect(core.classifyDocument([], null).documentType).toBe("other");
  });
});

describe("receipt data", () => {
  it.each([
    ["12,50", "12.50"],
    ["12.5", "12.50"],
    ["1.234,56", "1234.56"],
    ["1,234.56", "1234.56"],
    ["1'234.56", "1234.56"],
    ["-3", "-3.00"],
    ["7", "7.00"],
    ["1.234", "1234.00"],
    ["abc", null],
    ["1,2,3", null],
    ["", null],
  ])("reads the amount %j as %j", (input, expected) => {
    expect(normalizeAmount(input)).toBe(expected);
  });

  it.each([
    ["2", "2"],
    ["0,345", "0.345"],
    ["5.50", "5.5"],
    ["19%", "19"],
    ["x", null],
  ])("reads the quantity or rate %j as %j", (input, expected) => {
    expect(normalizeDecimal(input)).toBe(expected);
  });

  it("keeps the sources of a value that the user did not change", () => {
    const read = {
      value: "4.50",
      confidence: 0.7,
      sources: [{ page: 0, bounds: { x: 1, y: 1, width: 1, height: 1 } }],
    };
    expect(editField(read, "4.50")).toBe(read);
    expect(editField(read, "5.00")).toEqual(userField("5.00"));
    expect(editField(read, null)).toBeNull();
  });

  it("rejects stored data that is not valid", () => {
    const bad = (edit: (r: Record<string, unknown>) => void) => {
      const raw = JSON.parse(JSON.stringify({ ...emptyReceipt(), total: userField("1.00") }));
      edit(raw);
      return () => parseReceipt(raw);
    };
    expect(bad(() => {})).not.toThrow();
    expect(bad((r) => ((r.total as { value: string }).value = "1,00"))).toThrow(ReceiptFormatError);
    expect(bad((r) => (r.date = userField("2026-02-30")))).toThrow(/date/);
    expect(bad((r) => (r.currency = userField("XYZ")))).toThrow(/currency/);
    expect(bad((r) => ((r.total as { confidence: number }).confidence = 2))).toThrow(/confidence/);
    expect(bad((r) => (r.items = Array.from({ length: 501 }, () => null)))).toThrow(/items/);
  });

  it("exports plain values as JSON and CSV", () => {
    const receipt: ReceiptData = {
      ...emptyReceipt(),
      merchant: userField('=cmd|"x"'),
      date: userField("2026-12-18"),
      currency: userField("EUR"),
      total: userField("12.50"),
      taxes: [{ label: "A", rate: userField("19"), amount: userField("2.00") }],
      items: [
        {
          description: userField("Bread, white"),
          quantity: userField("2"),
          unitPrice: userField("6.25"),
          amount: userField("12.50"),
        },
      ],
    };
    expect(JSON.parse(receiptJson(receipt))).toMatchObject({
      merchant: '=cmd|"x"',
      total: "12.50",
      items: [{ description: "Bread, white", quantity: "2", unitPrice: "6.25", amount: "12.50" }],
    });
    expect(receiptCsv(receipt).split("\r\n")).toEqual([
      "kind,description,quantity,unit_price,amount,rate",
      `merchant,"'=cmd|""x""",,,,`,
      "date,2026-12-18,,,,",
      "currency,EUR,,,,",
      'item,"Bread, white",2,6.25,12.50,',
      "tax,A,,,2.00,19",
      "total,,,,12.50,",
      "",
    ]);
  });
});

describe("receipt form", () => {
  const read: ReceiptData = {
    ...emptyReceipt(),
    total: {
      value: "9.00",
      confidence: 0.7,
      sources: [{ page: 0, bounds: { x: 1, y: 1, width: 1, height: 1 } }],
    },
    items: [
      {
        description: userField("PAINE"),
        quantity: null,
        unitPrice: null,
        amount: { value: "9.00", confidence: 0.6, sources: [] },
      },
    ],
  };

  it("keeps unchanged values and stores typed values in canonical form", () => {
    const draft = toDraft(read);
    draft.merchant = "  Corner shop ";
    draft.items[0]!.quantity = "2";
    draft.items.push({ description: "LAPTE", quantity: "", unitPrice: "", amount: "6,49" });
    const result = fromDraft(read, draft);
    expect(result.errors).toBeNull();
    expect(result.receipt?.total).toBe(read.total);
    expect(result.receipt?.merchant).toEqual(userField("Corner shop"));
    expect(result.receipt?.items[0]?.amount).toBe(read.items[0]?.amount);
    expect(result.receipt?.items[0]?.quantity).toEqual(userField("2"));
    expect(result.receipt?.items[1]?.amount).toEqual(userField("6.49"));
  });

  it("reports each value that is not valid", () => {
    const draft = toDraft(read);
    draft.total = "nine";
    draft.date = "2026-13-01";
    draft.items[0]!.amount = "";
    draft.items[0]!.description = " ";
    expect(fromDraft(read, draft).errors).toEqual({
      total: "Enter an amount such as 12.50.",
      date: "Enter a date as YYYY-MM-DD.",
      "items.0.amount": "Enter an amount.",
      "items.0.description": "Enter a description.",
    });
  });
});
