<script lang="ts">
  interface Props {
    open: boolean;
    title: string;
    message: string;
    confirmLabel: string;
    danger?: boolean;
    onConfirm: () => void;
    onCancel: () => void;
  }

  let { open, title, message, confirmLabel, danger = false, onConfirm, onCancel }: Props = $props();

  let dialog = $state<HTMLDialogElement>();

  $effect(() => {
    if (!dialog) return;
    if (open && !dialog.open) dialog.showModal();
    else if (!open && dialog.open) dialog.close();
  });
</script>

<dialog
  bind:this={dialog}
  aria-labelledby="confirm-title"
  oncancel={(event) => {
    event.preventDefault();
    onCancel();
  }}
>
  <h2 id="confirm-title">{title}</h2>
  <p>{message}</p>
  <div class="buttons">
    <button type="button" class="btn" onclick={onCancel}>Cancel</button>
    <button type="button" class="btn" class:btn-danger={danger} class:btn-primary={!danger} onclick={onConfirm}>
      {confirmLabel}
    </button>
  </div>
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
    margin: 0 0 var(--space-2);
    font-size: 1.1rem;
  }

  p {
    margin: 0 0 var(--space-5);
    color: var(--text-muted);
  }

  .buttons {
    display: flex;
    justify-content: flex-end;
    flex-wrap: wrap;
    gap: var(--space-2);
  }
</style>
