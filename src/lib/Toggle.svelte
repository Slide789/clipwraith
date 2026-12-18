<script lang="ts">
  let {
    checked,
    label,
    onchange,
  }: { checked: boolean; label: string; onchange: (value: boolean) => void } = $props();
</script>

<button
  type="button"
  role="switch"
  aria-checked={checked}
  aria-label={label}
  class="toggle"
  class:on={checked}
  onclick={() => onchange(!checked)}
>
  <span class="knob"></span>
</button>

<style>
  .toggle {
    position: relative;
    flex: none;
    width: 40px;
    height: 20px;
    padding: 0;
    border-radius: var(--cw-radius-pill);
    border: 1px solid var(--cw-text-muted);
    background: transparent;
    cursor: pointer;
    transition:
      background-color var(--cw-motion-fast),
      border-color var(--cw-motion-fast);
  }
  .toggle.on {
    background: var(--cw-accent);
    border-color: var(--cw-accent);
  }
  .knob {
    position: absolute;
    top: 3px;
    left: 3px;
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: var(--cw-text-muted);
    transition: transform var(--cw-motion-fast);
  }
  .on .knob {
    transform: translateX(20px);
    background: var(--cw-on-accent);
  }
  @media (forced-colors: active) {
    .toggle.on {
      background: Highlight;
    }
  }
</style>
