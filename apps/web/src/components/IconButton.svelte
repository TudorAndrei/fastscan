<script lang="ts">
  import Icon, { type IconName } from "./Icon.svelte";

  interface Props {
    icon: IconName;
    label: string;
    onclick?: (event: MouseEvent) => void;
    disabled?: boolean;
    variant?: "plain" | "danger";
  }

  let { icon, label, onclick, disabled = false, variant = "plain" }: Props = $props();
</script>

<button
  type="button"
  class="icon-button"
  class:danger={variant === "danger"}
  aria-label={label}
  title={label}
  {disabled}
  {onclick}
>
  <Icon name={icon} />
</button>

<style>
  .icon-button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: var(--tap);
    height: var(--tap);
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: inherit;
    cursor: pointer;
  }

  .icon-button:hover:not(:disabled) {
    background: var(--surface-2);
  }

  .icon-button:disabled {
    opacity: 0.4;
    cursor: default;
  }

  .danger {
    color: var(--danger);
  }
</style>
