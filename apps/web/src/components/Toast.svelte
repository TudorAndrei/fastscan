<script lang="ts">
  import IconButton from "./IconButton.svelte";

  interface Props {
    message: string;
    actionLabel?: string;
    onAction?: () => void;
    onDismiss: () => void;
    /** Closes the toast after this many milliseconds. Hover or focus pauses the timer. */
    timeoutMs?: number;
  }

  let { message, actionLabel, onAction, onDismiss, timeoutMs }: Props = $props();

  let paused = $state(false);

  $effect(() => {
    if (timeoutMs === undefined || paused) return;
    const timer = setTimeout(onDismiss, timeoutMs);
    return () => clearTimeout(timer);
  });
</script>

<div
  class="toast"
  role="status"
  onpointerenter={() => (paused = true)}
  onpointerleave={() => (paused = false)}
  onfocusin={() => (paused = true)}
  onfocusout={() => (paused = false)}
>
  <span class="message">{message}</span>
  {#if actionLabel && onAction}
    <button type="button" class="action" onclick={onAction}>{actionLabel}</button>
  {/if}
  <IconButton icon="close" label="Dismiss" onclick={onDismiss} />
</div>

<style>
  .toast {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    max-width: 480px;
    width: 100%;
    padding: var(--space-1) var(--space-1) var(--space-1) var(--space-4);
    border-radius: var(--radius);
    background: var(--text);
    color: var(--bg);
    box-shadow: var(--shadow);
    pointer-events: auto;
  }

  .message {
    flex: 1;
    min-width: 0;
  }

  .action {
    min-height: var(--tap);
    padding: 0 var(--space-3);
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: inherit;
    font-weight: 650;
    text-decoration: underline;
    cursor: pointer;
  }
</style>
