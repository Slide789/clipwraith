<script lang="ts">
  // Logo mark from docs/brand/logo-mark-mono.svg, drawn in currentColor.
  let { size = 24 }: { size?: number } = $props();
  const maskId = `cw-ghost-cut-${Math.random().toString(36).slice(2)}`;
</script>

<svg width={size} height={size} viewBox="0 0 24 24" aria-hidden="true">
  <mask id={maskId}>
    <rect width="24" height="24" fill="white" />
    <rect x="8.6" y="5.6" width="6.8" height="1.3" fill="black" />
    <rect x="9" y="10.5" width="6" height="1.9" rx=".6" fill="black" />
    <rect x="9" y="14.2" width="4" height="1.9" rx=".6" fill="black" />
  </mask>
  <g mask="url(#{maskId})" fill="currentColor">
    <path d="M5.5 22V10.5a6.5 6.5 0 0 1 13 0V22l-2.17-1.5L14.17 22 12 20.5 9.83 22l-2.16-1.5Z" />
    <rect x="8.6" y="2" width="6.8" height="4.2" rx="1.2" />
  </g>
</svg>
