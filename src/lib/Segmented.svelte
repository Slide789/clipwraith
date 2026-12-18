<script lang="ts">
  let {
    value,
    options,
    label,
    onchange,
  }: {
    value: string;
    options: { value: string; label: string }[];
    label: string;
    onchange: (value: string) => void;
  } = $props();
</script>

<div class="segmented" role="radiogroup" aria-label={label}>
  {#each options as o (o.value)}
    <button
      type="button"
      role="radio"
      aria-checked={value === o.value}
      class:active={value === o.value}
      onclick={() => onchange(o.value)}
    >
      {o.label}
    </button>
  {/each}
</div>

<style>
  .segmented {
    display: inline-flex;
    flex: none;
    padding: 2px;
    gap: 2px;
    border-radius: var(--cw-radius-control);
    border: 1px solid var(--cw-border-control);
    background: var(--cw-surface-input);
  }
  button {
    height: 28px;
    padding: 0 10px;
    border: 0;
    border-radius: 5px;
    background: none;
    color: var(--cw-text-secondary);
    font-size: 13px;
    cursor: pointer;
    white-space: nowrap;
  }
  button.active {
    background: var(--cw-accent);
    color: var(--cw-on-accent);
  }
</style>
