<script lang="ts">
  import { untrack } from "svelte";
  import { documentAnalyzer } from "../extract";
  import { download } from "../lib/download";
  import { fileName } from "../lib/format";
  import {
    CURRENCIES,
    emptyReceipt,
    fromDraft,
    receiptCsv,
    receiptJson,
    toDraft,
    type DraftErrors,
    type ReceiptDraft,
  } from "../lib/receipt";
  import type { DocumentRecord, ExtractedField, ReceiptData } from "../lib/types";
  import { documentStore } from "../storage";
  import IconButton from "./IconButton.svelte";

  interface Props {
    document: DocumentRecord;
    /** Called with the stored document after a change. */
    onChange: (document: DocumentRecord) => void;
  }

  let { document: doc, onChange }: Props = $props();

  /** Below this confidence a read value gets a "check this value" hint. */
  const LOW_CONFIDENCE = 0.6;

  const receipt = $derived(doc.receipt ?? emptyReceipt());
  let draft = $state<ReceiptDraft>(toDraft(emptyReceipt()));
  let dirty = $state(false);
  let errors = $state<DraftErrors>({});
  let status = $state("");
  let busy = $state(false);
  let addItemButton = $state<HTMLButtonElement>();
  let addTaxButton = $state<HTMLButtonElement>();

  // A new analysis result replaces the form, unless the user is editing it.
  $effect(() => {
    const next = receipt;
    untrack(() => {
      if (!dirty) draft = toDraft(next);
    });
  });

  function edited(): void {
    dirty = true;
    status = "";
  }

  function lowConfidence(field: ExtractedField<unknown> | null | undefined): boolean {
    return !!field && field.sources.length > 0 && field.confidence < LOW_CONFIDENCE;
  }

  /** The draft as receipt data, or null with the errors shown. */
  function checked(): ReceiptData | null {
    const result = fromDraft(receipt, $state.snapshot(draft) as ReceiptDraft);
    errors = result.errors ?? {};
    if (result.errors) {
      status = "Some values are not valid. Correct the marked fields.";
      return null;
    }
    return result.receipt;
  }

  async function save(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const next = checked();
    if (!next) return;
    busy = true;
    try {
      await documentStore.setReceipt(doc.id, next);
      const stored = await documentStore.getDocument(doc.id);
      dirty = false;
      status = "Saved the receipt details.";
      if (stored) onChange(stored);
    } catch (cause) {
      status = `Could not save: ${cause instanceof Error ? cause.message : String(cause)}`;
    } finally {
      busy = false;
    }
  }

  async function readAgain(): Promise<void> {
    busy = true;
    status = "Reading the receipt…";
    try {
      if (doc.receiptSource === "user") await documentStore.setReceipt(doc.id, null);
      dirty = false;
      errors = {};
      const stored = await documentAnalyzer.readReceipt(doc.id);
      if (stored) onChange(stored);
      status = stored?.receipt
        ? "Read the receipt details from the recognized text."
        : "No recognized text. Turn on text recognition in Settings, then edit a page to read it again.";
    } catch (cause) {
      status = `Could not read the receipt: ${cause instanceof Error ? cause.message : String(cause)}`;
    } finally {
      busy = false;
    }
  }

  async function copyJson(): Promise<void> {
    const data = checked();
    if (!data) return;
    try {
      await navigator.clipboard.writeText(receiptJson(data));
      status = "Copied the receipt details as JSON.";
    } catch {
      status = "Could not copy. Use Export JSON instead.";
    }
  }

  function exportAs(kind: "json" | "csv"): void {
    const data = checked();
    if (!data) return;
    const file =
      kind === "json"
        ? new File([receiptJson(data)], fileName(doc.title, "json"), { type: "application/json" })
        : new File([receiptCsv(data)], fileName(doc.title, "csv"), { type: "text/csv" });
    download(file);
    status = `Exported the receipt details as ${kind.toUpperCase()}.`;
  }

  function addItem(): void {
    draft.items.push({ description: "", quantity: "", unitPrice: "", amount: "" });
    edited();
  }

  function addTax(): void {
    draft.taxes.push({ label: "", rate: "", amount: "" });
    edited();
  }

  const id = (key: string): string => `receipt-${key.replace(/\./g, "-")}`;
  const describedBy = (key: string, low: boolean): string | undefined =>
    [errors[key] ? `${id(key)}-error` : "", low ? `${id(key)}-hint` : ""].filter(Boolean).join(" ") ||
    undefined;
</script>

{#snippet note(key: string, low: boolean)}
  {#if errors[key]}
    <span class="field-error" id={`${id(key)}-error`}>{errors[key]}</span>
  {:else if low}
    <span class="field-hint" id={`${id(key)}-hint`}>Read with low confidence. Check this value.</span>
  {/if}
{/snippet}

{#snippet input(
  key: string,
  label: string,
  get: () => string,
  set: (value: string) => void,
  options: { mode?: "decimal" | "text"; type?: string; low?: boolean; autocomplete?: "organization" | "off" } = {},
)}
  <div class="field">
    <label for={id(key)}>{label}</label>
    <input
      id={id(key)}
      type={options.type ?? "text"}
      inputmode={options.mode ?? "text"}
      autocomplete={options.autocomplete ?? "off"}
      value={get()}
      oninput={(event) => {
        set(event.currentTarget.value);
        edited();
      }}
      aria-invalid={errors[key] ? "true" : undefined}
      aria-describedby={describedBy(key, options.low ?? false)}
    />
    {@render note(key, options.low ?? false)}
  </div>
{/snippet}

<section class="receipt" aria-labelledby="receipt-heading">
  <div class="receipt-head">
    <h2 id="receipt-heading">Receipt details</h2>
    {#if doc.receiptSource === "user"}
      <span class="badge">Edited</span>
    {/if}
  </div>

  {#if !doc.receipt && !dirty}
    <p class="muted">
      The details are read from the recognized text of the pages. You can also type them.
    </p>
  {/if}

  <form onsubmit={save} novalidate>
    <div class="grid">
      {@render input("merchant", "Merchant", () => draft.merchant, (v) => (draft.merchant = v), {
        low: lowConfidence(receipt.merchant),
        autocomplete: "organization",
      })}
      {@render input("taxId", "Tax ID", () => draft.taxId, (v) => (draft.taxId = v), {
        low: lowConfidence(receipt.taxId),
      })}
      {@render input("date", "Date", () => draft.date, (v) => (draft.date = v), {
        type: "date",
        low: lowConfidence(receipt.date),
      })}
      {@render input("time", "Time", () => draft.time, (v) => (draft.time = v), {
        type: "time",
        low: lowConfidence(receipt.time),
      })}
      <label class="field">
        <span>Currency</span>
        <select
          value={draft.currency}
          onchange={(event) => {
            draft.currency = event.currentTarget.value as ReceiptDraft["currency"];
            edited();
          }}
        >
          <option value="">Not known</option>
          {#each CURRENCIES as currency (currency)}
            <option value={currency}>{currency}</option>
          {/each}
        </select>
      </label>
      <label class="field">
        <span>Payment</span>
        <select
          value={draft.paymentMethod}
          onchange={(event) => {
            draft.paymentMethod = event.currentTarget.value as ReceiptDraft["paymentMethod"];
            edited();
          }}
        >
          <option value="">Not known</option>
          <option value="cash">Cash</option>
          <option value="card">Card</option>
        </select>
      </label>
      {@render input("subtotal", "Subtotal", () => draft.subtotal, (v) => (draft.subtotal = v), {
        mode: "decimal",
        low: lowConfidence(receipt.subtotal),
      })}
      {@render input("total", "Total", () => draft.total, (v) => (draft.total = v), {
        mode: "decimal",
        low: lowConfidence(receipt.total),
      })}
    </div>

    <h3>Items</h3>
    {#if draft.items.length === 0}
      <p class="muted">No items.</p>
    {/if}
    {#each draft.items as item, index (index)}
      {@const read = receipt.items[index]}
      <fieldset class="row">
        <legend>Item {index + 1}</legend>
        <div class="row-fields">
          {@render input(
            `items.${index}.description`,
            "Description",
            () => item.description,
            (v) => (item.description = v),
            { low: lowConfidence(read?.description) },
          )}
          {@render input(
            `items.${index}.quantity`,
            "Quantity",
            () => item.quantity,
            (v) => (item.quantity = v),
            { mode: "decimal", low: lowConfidence(read?.quantity) },
          )}
          {@render input(
            `items.${index}.unitPrice`,
            "Unit price",
            () => item.unitPrice,
            (v) => (item.unitPrice = v),
            { mode: "decimal", low: lowConfidence(read?.unitPrice) },
          )}
          {@render input(
            `items.${index}.amount`,
            "Amount",
            () => item.amount,
            (v) => (item.amount = v),
            { mode: "decimal", low: lowConfidence(read?.amount) },
          )}
        </div>
        <IconButton
          icon="trash"
          label={`Remove item ${index + 1}`}
          onclick={() => {
            draft.items.splice(index, 1);
            edited();
            // The button goes away with the row; keep focus in the list controls.
            addItemButton?.focus();
          }}
        />
      </fieldset>
    {/each}
    <button type="button" class="btn" bind:this={addItemButton} onclick={addItem}>Add item</button>

    <h3>Tax</h3>
    {#if draft.taxes.length === 0}
      <p class="muted">No tax lines.</p>
    {/if}
    {#each draft.taxes as tax, index (index)}
      {@const read = receipt.taxes[index]}
      <fieldset class="row">
        <legend>Tax line {index + 1}</legend>
        <div class="row-fields">
          {@render input(`taxes.${index}.label`, "Class", () => tax.label, (v) => (tax.label = v))}
          {@render input(`taxes.${index}.rate`, "Rate (%)", () => tax.rate, (v) => (tax.rate = v), {
            mode: "decimal",
            low: lowConfidence(read?.rate),
          })}
          {@render input(`taxes.${index}.amount`, "Amount", () => tax.amount, (v) => (tax.amount = v), {
            mode: "decimal",
            low: lowConfidence(read?.amount),
          })}
        </div>
        <IconButton
          icon="trash"
          label={`Remove tax line ${index + 1}`}
          onclick={() => {
            draft.taxes.splice(index, 1);
            edited();
            addTaxButton?.focus();
          }}
        />
      </fieldset>
    {/each}
    <button type="button" class="btn" bind:this={addTaxButton} onclick={addTax}>Add tax line</button>

    <div class="buttons">
      <button type="submit" class="btn btn-primary" disabled={busy || !dirty}>Save details</button>
      <button type="button" class="btn" disabled={busy} onclick={() => void readAgain()}>
        {doc.receipt ? "Read again" : "Read receipt details"}
      </button>
      <button type="button" class="btn" disabled={busy} onclick={() => void copyJson()}>Copy JSON</button>
      <button type="button" class="btn" disabled={busy} onclick={() => exportAs("json")}>Export JSON</button>
      <button type="button" class="btn" disabled={busy} onclick={() => exportAs("csv")}>Export CSV</button>
    </div>
    <p class="status" role="status">{status}</p>
  </form>
</section>

<style>
  .receipt {
    margin-bottom: var(--space-4);
    padding: var(--space-3) var(--space-4);
    border-radius: var(--radius);
    background: var(--surface);
    box-shadow: var(--shadow);
  }

  .receipt-head {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  h2 {
    margin: 0;
    font-size: 1.05rem;
  }

  h3 {
    margin: var(--space-4) 0 var(--space-2);
    font-size: 0.95rem;
  }

  .badge {
    padding: 0 var(--space-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    font-size: 0.8rem;
    color: var(--text-muted);
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 200px), 1fr));
    gap: var(--space-3) var(--space-4);
    margin-top: var(--space-3);
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    min-width: 0;
  }

  .field > span:first-child,
  .field > label {
    font-size: 0.85rem;
    color: var(--text-muted);
  }

  .field input,
  .field select {
    width: 100%;
    min-height: var(--tap);
    padding: 0 var(--space-3);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--surface);
    color: var(--text);
    font: inherit;
  }

  .field input[aria-invalid="true"] {
    border-color: var(--danger);
    border-width: 2px;
  }

  .field-error {
    font-size: 0.85rem;
    color: var(--danger);
  }

  .field-hint {
    font-size: 0.85rem;
    font-weight: 600;
    color: var(--text-muted);
  }

  .row {
    display: flex;
    align-items: flex-start;
    gap: var(--space-2);
    margin: 0 0 var(--space-2);
    padding: var(--space-2) var(--space-3);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
  }

  .row legend {
    padding: 0 var(--space-1);
    font-size: 0.85rem;
    color: var(--text-muted);
  }

  .row-fields {
    display: grid;
    flex: 1;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 140px), 1fr));
    gap: var(--space-2) var(--space-3);
    min-width: 0;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin-top: var(--space-4);
  }

  .muted {
    color: var(--text-muted);
  }
</style>
