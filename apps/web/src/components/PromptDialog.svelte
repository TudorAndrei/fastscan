<script lang="ts">
  interface Props {
    open: boolean;
    title: string;
    /** Label of the text field. */
    label: string;
    /** Text in the field when the dialog opens. */
    value?: string;
    confirmLabel: string;
    maxLength?: number;
    /** Shown under the field, e.g. when the name is in use. */
    error?: string | null;
    onConfirm: (value: string) => void;
    onCancel: () => void;
  }

  let {
    open,
    title,
    label,
    value = "",
    confirmLabel,
    maxLength = 80,
    error = null,
    onConfirm,
    onCancel,
  }: Props = $props();

  const uid = $props.id();
  let dialog = $state<HTMLDialogElement>();
  let draft = $state("");

  $effect(() => {
    if (!dialog) return;
    if (open && !dialog.open) {
      draft = value;
      dialog.showModal();
    } else if (!open && dialog.open) {
      dialog.close();
    }
  });
</script>

<dialog
  bind:this={dialog}
  aria-labelledby={`${uid}-title`}
  oncancel={(event) => {
    event.preventDefault();
    onCancel();
  }}
>
  <form
    onsubmit={(event) => {
      event.preventDefault();
      onConfirm(draft);
    }}
  >
    <h2 id={`${uid}-title`}>{title}</h2>
    <label class="field">
      <span>{label}</span>
      <input
        type="text"
        bind:value={draft}
        required
        maxlength={maxLength}
        autocomplete="off"
        aria-invalid={error ? "true" : undefined}
        aria-describedby={error ? `${uid}-error` : undefined}
      />
    </label>
    {#if error}
      <p id={`${uid}-error`} class="error" role="alert">{error}</p>
    {/if}
    <div class="buttons">
      <button type="button" class="btn" onclick={onCancel}>Cancel</button>
      <button type="submit" class="btn btn-primary">{confirmLabel}</button>
    </div>
  </form>
</dialog>

<style>
  dialog {
    width: min(360px, calc(100vw - 2 * var(--space-4)));
    padding: var(--space-5);
    border: 0;
    border-radius: var(--radius-lg);
    background: var(--surface);
    color: var(--text);
    box-shadow: var(--shadow);
  }

  dialog::backdrop {
    background: rgb(0 0 0 / 0.45);
  }

  h2 {
    margin: 0 0 var(--space-4);
    font-size: 1.1rem;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }

  input {
    min-height: var(--tap);
    padding: 0 var(--space-3);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--surface);
    color: var(--text);
    font: inherit;
  }

  .error {
    margin: var(--space-2) 0 0;
    color: var(--danger);
  }

  .buttons {
    display: flex;
    justify-content: flex-end;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin-top: var(--space-5);
  }
</style>
