// Document types and receipt data: labels, validation of stored or imported data,
// user edits, and JSON/CSV export.

import type {
  BoundingBox,
  Currency,
  DocumentType,
  ExtractedField,
  FieldSource,
  LineItem,
  PaymentMethod,
  ReceiptData,
  TaxLine,
} from "./types";

export const DOCUMENT_TYPES: readonly DocumentType[] = [
  "receipt",
  "invoice",
  "contract",
  "businessCard",
  "book",
  "handwrittenNote",
  "other",
];

export const DOCUMENT_TYPE_LABELS: Record<DocumentType, string> = {
  receipt: "Receipt",
  invoice: "Invoice",
  contract: "Contract",
  businessCard: "Business card",
  book: "Book",
  handwrittenNote: "Handwritten note",
  other: "Other",
};

export const CURRENCIES: readonly Currency[] = ["RON", "EUR", "USD", "GBP", "CHF"];
export const PAYMENT_METHODS: readonly PaymentMethod[] = ["cash", "card"];

export function parseDocumentType(value: unknown): DocumentType | undefined {
  return DOCUMENT_TYPES.find((candidate) => candidate === value);
}

/** Limits for stored receipt data; they bound what a backup can make the app keep. */
export const RECEIPT_LIMITS = {
  text: 500,
  items: 500,
  taxes: 50,
  sources: 64,
  pages: 1_000,
  coordinate: 100_000,
} as const;

const MONEY = /^-?\d{1,15}\.\d{2}$/;
const DECIMAL = /^-?\d{1,9}(\.\d{1,3})?$/;
const TIME = /^([01]\d|2[0-3]):[0-5]\d(:[0-5]\d)?$/;

function isDate(value: string): boolean {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(value);
  if (!match) return false;
  const [year, month, day] = [Number(match[1]), Number(match[2]), Number(match[3])];
  const date = new Date(Date.UTC(year, month - 1, day));
  return (
    date.getUTCFullYear() === year && date.getUTCMonth() === month - 1 && date.getUTCDate() === day
  );
}

export class ReceiptFormatError extends Error {
  constructor(what: string) {
    super(`receipt ${what} is not valid`);
    this.name = "ReceiptFormatError";
  }
}

type Raw = Record<string, unknown>;

function object(value: unknown, what: string): Raw {
  if (typeof value !== "object" || value === null || Array.isArray(value))
    throw new ReceiptFormatError(what);
  return value as Raw;
}

function list(value: unknown, what: string, max: number): unknown[] {
  if (!Array.isArray(value) || value.length > max) throw new ReceiptFormatError(what);
  return value;
}

function number(value: unknown, what: string, min: number, max: number): number {
  if (typeof value !== "number" || !Number.isFinite(value) || value < min || value > max) {
    throw new ReceiptFormatError(what);
  }
  return value;
}

function source(value: unknown): FieldSource {
  const raw = object(value, "source");
  const box = object(raw.bounds, "source box");
  const c = (v: unknown): number => number(v, "source box", 0, RECEIPT_LIMITS.coordinate);
  const page = number(raw.page, "source page", 0, RECEIPT_LIMITS.pages);
  if (!Number.isInteger(page)) throw new ReceiptFormatError("source page");
  const bounds: BoundingBox = {
    x: c(box.x),
    y: c(box.y),
    width: c(box.width),
    height: c(box.height),
  };
  return { page, bounds };
}

function field<T extends string>(
  value: unknown,
  what: string,
  check: (v: string) => v is T,
): ExtractedField<T> {
  const raw = object(value, what);
  if (typeof raw.value !== "string" || !check(raw.value)) throw new ReceiptFormatError(what);
  return {
    value: raw.value,
    confidence: number(raw.confidence, `${what} confidence`, 0, 1),
    sources: list(raw.sources, `${what} sources`, RECEIPT_LIMITS.sources).map(source),
  };
}

function optional<T extends string>(
  value: unknown,
  what: string,
  check: (v: string) => v is T,
): ExtractedField<T> | null {
  return value === null || value === undefined ? null : field(value, what, check);
}

const isText = (v: string): v is string => v.length <= RECEIPT_LIMITS.text;
const isMoney = (v: string): v is string => MONEY.test(v);
const isDecimal = (v: string): v is string => DECIMAL.test(v);
const isDateText = (v: string): v is string => isDate(v);
const isTime = (v: string): v is string => TIME.test(v);
const isCurrency = (v: string): v is Currency => (CURRENCIES as readonly string[]).includes(v);
const isPayment = (v: string): v is PaymentMethod =>
  (PAYMENT_METHODS as readonly string[]).includes(v);

/** Checks receipt data from storage or a backup. Throws ReceiptFormatError. */
export function parseReceipt(value: unknown): ReceiptData {
  const raw = object(value, "data");
  const tax = (item: unknown): TaxLine => {
    const t = object(item, "tax line");
    let label: string | null = null;
    if (t.label !== null && t.label !== undefined) {
      if (typeof t.label !== "string" || t.label.length > 8)
        throw new ReceiptFormatError("tax label");
      label = t.label;
    }
    return {
      label,
      rate: optional(t.rate, "tax rate", isDecimal),
      amount: field(t.amount, "tax amount", isMoney),
    };
  };
  const item = (entry: unknown): LineItem => {
    const i = object(entry, "item");
    return {
      description: field(i.description, "item description", isText),
      quantity: optional(i.quantity, "item quantity", isDecimal),
      unitPrice: optional(i.unitPrice, "item unit price", isMoney),
      amount: field(i.amount, "item amount", isMoney),
    };
  };
  return {
    merchant: optional(raw.merchant, "merchant", isText),
    taxId: optional(raw.taxId, "tax id", isText),
    date: optional(raw.date, "date", isDateText),
    time: optional(raw.time, "time", isTime),
    currency: optional(raw.currency, "currency", isCurrency),
    subtotal: optional(raw.subtotal, "subtotal", isMoney),
    total: optional(raw.total, "total", isMoney),
    taxes: list(raw.taxes ?? [], "tax lines", RECEIPT_LIMITS.taxes).map(tax),
    paymentMethod: optional(raw.paymentMethod, "payment method", isPayment),
    items: list(raw.items ?? [], "items", RECEIPT_LIMITS.items).map(item),
  };
}

// ---- User edits ----

/**
 * Reads an amount typed in any of the supported locales: "12,50", "12.5", "1.234,56",
 * "1,234.56", "-3". Returns the canonical form ("12.50") or null.
 */
export function normalizeAmount(text: string): string | null {
  const trimmed = text.trim().replace(/\s/g, "");
  const match = /^(-?)([\d.,']+)$/.exec(trimmed);
  if (!match) return null;
  const [, sign, body] = match as unknown as [string, string, string];
  const last = Math.max(body.lastIndexOf("."), body.lastIndexOf(","));
  let int = body;
  let frac = "";
  if (last >= 0 && body.length - last - 1 <= 2) {
    int = body.slice(0, last);
    frac = body.slice(last + 1);
  }
  if (!/^\d{1,3}([.,']\d{3})*$|^\d+$/.test(int || "0")) return null;
  const digits = (int || "0").replace(/[.,']/g, "");
  if (digits.length > 15) return null;
  const value = `${sign}${String(Number(digits))}.${frac.padEnd(2, "0")}`;
  return value === "-0.00" ? "0.00" : value;
}

/** Reads a quantity or rate: "2", "0,345", "5.5". Returns the canonical form or null. */
export function normalizeDecimal(text: string): string | null {
  const t = text.trim().replace(",", ".").replace(/%$/, "").trim();
  if (!DECIMAL.test(t)) return null;
  const [int = "0", frac = ""] = t.split(".");
  const trimmedFrac = frac.replace(/0+$/, "");
  return `${String(Number(int))}${trimmedFrac ? `.${trimmedFrac}` : ""}`;
}

/** A value the user typed: full confidence, no source words. */
export function userField<T>(value: T): ExtractedField<T> {
  return { value, confidence: 1, sources: [] };
}

/** Keeps `previous` (with its sources) when the value did not change. */
export function editField<T>(
  previous: ExtractedField<T> | null,
  value: T | null,
): ExtractedField<T> | null {
  if (value === null) return null;
  if (previous && previous.value === value) return previous;
  return userField(value);
}

export function emptyReceipt(): ReceiptData {
  return {
    merchant: null,
    taxId: null,
    date: null,
    time: null,
    currency: null,
    subtotal: null,
    total: null,
    taxes: [],
    paymentMethod: null,
    items: [],
  };
}

// ---- Export ----

/** Plain values without confidence and sources, for copying and export. */
export function receiptValues(receipt: ReceiptData): Record<string, unknown> {
  const v = <T>(f: ExtractedField<T> | null): T | null => f?.value ?? null;
  return {
    merchant: v(receipt.merchant),
    taxId: v(receipt.taxId),
    date: v(receipt.date),
    time: v(receipt.time),
    currency: v(receipt.currency),
    subtotal: v(receipt.subtotal),
    total: v(receipt.total),
    paymentMethod: v(receipt.paymentMethod),
    taxes: receipt.taxes.map((t) => ({ label: t.label, rate: v(t.rate), amount: t.amount.value })),
    items: receipt.items.map((i) => ({
      description: i.description.value,
      quantity: v(i.quantity),
      unitPrice: v(i.unitPrice),
      amount: i.amount.value,
    })),
  };
}

export function receiptJson(receipt: ReceiptData): string {
  return `${JSON.stringify(receiptValues(receipt), null, 2)}\n`;
}

/** Quotes a CSV cell; text that a spreadsheet would run as a formula gets a leading quote. */
function cell(value: string | null, text = true): string {
  let s = value ?? "";
  if (text && /^[=+\-@\t\r]/.test(s)) s = `'${s}`;
  return /[",\r\n]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s;
}

/**
 * One row per value: header fields, items, tax lines and totals. Columns:
 * kind, description, quantity, unit_price, amount, rate.
 */
export function receiptCsv(receipt: ReceiptData): string {
  const rows: string[][] = [["kind", "description", "quantity", "unit_price", "amount", "rate"]];
  const info = (kind: string, value: string | null | undefined): void => {
    if (value) rows.push([kind, cell(value), "", "", "", ""]);
  };
  info("merchant", receipt.merchant?.value);
  info("tax_id", receipt.taxId?.value);
  info("date", receipt.date?.value);
  info("time", receipt.time?.value);
  info("currency", receipt.currency?.value);
  info("payment", receipt.paymentMethod?.value);
  for (const item of receipt.items) {
    rows.push([
      "item",
      cell(item.description.value),
      cell(item.quantity?.value ?? null, false),
      cell(item.unitPrice?.value ?? null, false),
      cell(item.amount.value, false),
      "",
    ]);
  }
  for (const tax of receipt.taxes) {
    rows.push([
      "tax",
      cell(tax.label),
      "",
      "",
      cell(tax.amount.value, false),
      cell(tax.rate?.value ?? null, false),
    ]);
  }
  if (receipt.subtotal)
    rows.push(["subtotal", "", "", "", cell(receipt.subtotal.value, false), ""]);
  if (receipt.total) rows.push(["total", "", "", "", cell(receipt.total.value, false), ""]);
  return `${rows.map((row) => row.join(",")).join("\r\n")}\r\n`;
}

// ---- Form draft ----

/** Editable receipt values as typed text; "" means no value. */
export interface ReceiptDraft {
  merchant: string;
  taxId: string;
  date: string;
  time: string;
  currency: Currency | "";
  paymentMethod: PaymentMethod | "";
  subtotal: string;
  total: string;
  taxes: { label: string; rate: string; amount: string }[];
  items: { description: string; quantity: string; unitPrice: string; amount: string }[];
}

export function toDraft(receipt: ReceiptData): ReceiptDraft {
  const v = (f: ExtractedField<string> | null): string => f?.value ?? "";
  return {
    merchant: v(receipt.merchant),
    taxId: v(receipt.taxId),
    date: v(receipt.date),
    time: v(receipt.time),
    currency: receipt.currency?.value ?? "",
    paymentMethod: receipt.paymentMethod?.value ?? "",
    subtotal: v(receipt.subtotal),
    total: v(receipt.total),
    taxes: receipt.taxes.map((t) => ({
      label: t.label ?? "",
      rate: v(t.rate),
      amount: t.amount.value,
    })),
    items: receipt.items.map((i) => ({
      description: i.description.value,
      quantity: v(i.quantity),
      unitPrice: v(i.unitPrice),
      amount: i.amount.value,
    })),
  };
}

/** Field errors by key: "total", "items.0.amount", "taxes.1.rate"… */
export type DraftErrors = Record<string, string>;

/**
 * Checks a draft and builds receipt data from it. Values the user did not change keep their
 * sources and confidence; changed values become user values.
 */
export function fromDraft(
  previous: ReceiptData,
  draft: ReceiptDraft,
): { receipt: ReceiptData; errors: null } | { receipt: null; errors: DraftErrors } {
  const errors: DraftErrors = {};
  const text = (key: string, value: string): string | null => {
    const t = value.trim();
    if (t.length > RECEIPT_LIMITS.text)
      errors[key] = `Use at most ${RECEIPT_LIMITS.text} characters.`;
    return t === "" ? null : t;
  };
  const amount = (key: string, value: string, required = false): string | null => {
    if (value.trim() === "") {
      if (required) errors[key] = "Enter an amount.";
      return null;
    }
    const n = normalizeAmount(value);
    if (n === null) errors[key] = "Enter an amount such as 12.50.";
    return n;
  };
  const decimal = (key: string, value: string): string | null => {
    if (value.trim() === "") return null;
    const n = normalizeDecimal(value);
    if (n === null) errors[key] = "Enter a number such as 2 or 0.5.";
    return n;
  };
  const date = draft.date.trim();
  if (date !== "" && !isDate(date)) errors.date = "Enter a date as YYYY-MM-DD.";
  const time = draft.time.trim();
  if (time !== "" && !TIME.test(time)) errors.time = "Enter a time as HH:MM.";
  const merchant = text("merchant", draft.merchant);
  const taxId = text("taxId", draft.taxId);
  const subtotal = amount("subtotal", draft.subtotal);
  const total = amount("total", draft.total);
  const taxes = draft.taxes.map((t, i) => {
    const label = t.label.trim();
    if (label.length > 8) errors[`taxes.${i}.label`] = "Use at most 8 characters.";
    return {
      label: label === "" ? null : label,
      rate: decimal(`taxes.${i}.rate`, t.rate),
      amount: amount(`taxes.${i}.amount`, t.amount, true),
      before: previous.taxes[i],
    };
  });
  const items = draft.items.map((item, i) => {
    const description = text(`items.${i}.description`, item.description);
    if (description === null) errors[`items.${i}.description`] = "Enter a description.";
    return {
      description,
      quantity: decimal(`items.${i}.quantity`, item.quantity),
      unitPrice: amount(`items.${i}.unitPrice`, item.unitPrice),
      amount: amount(`items.${i}.amount`, item.amount, true),
      before: previous.items[i],
    };
  });
  if (items.length > RECEIPT_LIMITS.items)
    errors.items = `Use at most ${RECEIPT_LIMITS.items} items.`;
  if (taxes.length > RECEIPT_LIMITS.taxes)
    errors.taxes = `Use at most ${RECEIPT_LIMITS.taxes} tax lines.`;
  if (Object.keys(errors).length > 0) return { receipt: null, errors };
  return {
    errors: null,
    receipt: {
      merchant: editField(previous.merchant, merchant),
      taxId: editField(previous.taxId, taxId),
      date: editField(previous.date, date === "" ? null : date),
      time: editField(previous.time, time === "" ? null : time),
      currency: editField(previous.currency, draft.currency === "" ? null : draft.currency),
      paymentMethod: editField(
        previous.paymentMethod,
        draft.paymentMethod === "" ? null : draft.paymentMethod,
      ),
      subtotal: editField(previous.subtotal, subtotal),
      total: editField(previous.total, total),
      taxes: taxes.map((t) => ({
        label: t.label,
        rate: editField(t.before?.rate ?? null, t.rate),
        amount: editField(t.before?.amount ?? null, t.amount) ?? userField("0.00"),
      })),
      items: items.map((i) => ({
        description: editField(i.before?.description ?? null, i.description) ?? userField(""),
        quantity: editField(i.before?.quantity ?? null, i.quantity),
        unitPrice: editField(i.before?.unitPrice ?? null, i.unitPrice),
        amount: editField(i.before?.amount ?? null, i.amount) ?? userField("0.00"),
      })),
    },
  };
}
