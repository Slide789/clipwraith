<script lang="ts">
  import type { EntryView } from './api';
  import GhostMark from './GhostMark.svelte';
  import {
    appName,
    badgeColor,
    badgeInitial,
    relativeTime,
    remainingFraction,
    secretMeta,
    typeLabel,
  } from './format';

  /** Pointer press longer than this reveals a secret instead of pasting it. */
  const HOLD_DELAY_MS = 200;
  const RING_R = 9.75;
  const RING_C = 2 * Math.PI * RING_R;

  let {
    entry,
    index,
    selected,
    now,
    revealed = null,
    onselect,
    onactivate,
    onholdstart,
    onholdend,
  }: {
    entry: EntryView;
    index: number;
    selected: boolean;
    now: number;
    /** Plain text while the secret is held, otherwise null. */
    revealed?: string | null;
    onselect: () => void;
    onactivate: (plainText: boolean) => void;
    onholdstart: () => void;
    onholdend: () => void;
  } = $props();

  const secret = $derived(entry.secret);
  const app = $derived(appName(entry.sourceApp));
  const meta = $derived(
    secret
      ? [secretMeta(secret, now), app].filter(Boolean).join(' · ')
      : [
          entry.pinned ? 'Angeheftet' : null,
          typeLabel(entry),
          app,
          relativeTime(entry.copiedAtMs, now),
        ]
          .filter(Boolean)
          .join(' · '),
  );
  const mono = $derived(entry.looksLikeCode || entry.kind === 'link');
  const fraction = $derived(
    secret && secret.expiresAtMs !== null && !secret.kept
      ? remainingFraction(secret.detectedAtMs, secret.expiresAtMs, now)
      : null,
  );

  let holdTimer: ReturnType<typeof setTimeout> | undefined;
  let holding = false;

  function pointerDown(e: PointerEvent) {
    if (!secret || secret.wiped || e.button !== 0) return;
    holdTimer = setTimeout(() => {
      holding = true;
      onholdstart();
    }, HOLD_DELAY_MS);
  }

  function pointerUp() {
    clearTimeout(holdTimer);
    if (holding) {
      onholdend();
    }
  }

  function click(e: MouseEvent) {
    if (holding) {
      // The press revealed the secret; releasing it must not paste.
      holding = false;
      return;
    }
    if (secret?.wiped) return;
    onactivate(e.shiftKey);
  }
</script>

<div
  id="cw-row-{entry.id}"
  class="row"
  class:selected
  class:secret={secret && !secret.wiped}
  class:wiped={secret?.wiped}
  class:revealed={revealed !== null}
  role="option"
  aria-selected={selected}
  tabindex="-1"
  onmousemove={onselect}
  onpointerdown={pointerDown}
  onpointerup={pointerUp}
  onpointerleave={pointerUp}
  onclick={click}
  onkeydown={() => {}}
>
  {#if secret}
    <span class="secret-icon" aria-hidden="true">
      {#if revealed !== null}
        <svg width="16" height="16" viewBox="0 0 24 24" class="eye">
          <path d="M2 12s3.6-7 10-7 10 7 10 7-3.6 7-10 7S2 12 2 12Z" />
          <circle cx="12" cy="12" r="3" />
        </svg>
      {:else}
        <GhostMark size={16} />
      {/if}
    </span>
  {:else if entry.thumbnail}
    <img class="thumb" src={entry.thumbnail} alt="" />
  {:else}
    <span class="badge" style:background={badgeColor(app)} aria-hidden="true">
      {badgeInitial(app)}
    </span>
  {/if}
  <span class="body">
    <span class="title" class:mono={mono || secret}>
      {#if revealed !== null}{revealed}{:else}{entry.title}{/if}
    </span>
    <span class="meta">{meta}</span>
  </span>
  {#if fraction !== null && !secret?.wiped}
    <svg class="ring" width="22" height="22" viewBox="0 0 22 22" aria-hidden="true">
      <circle class="track" cx="11" cy="11" r={RING_R} />
      <circle
        class="progress"
        cx="11"
        cy="11"
        r={RING_R}
        stroke-dasharray={RING_C}
        stroke-dashoffset={RING_C * (1 - fraction)}
      />
    </svg>
  {:else}
    {#if entry.pinned}
      <svg class="pin" width="14" height="14" viewBox="0 0 24 24" aria-label="Angeheftet">
        <path d="M15 3l6 6-3 1-4 4 1 5-2 2-4-4-5 5-1-1 5-5-4-4 2-2 5 1 4-4z" />
      </svg>
    {/if}
    {#if index < 9 && !secret?.wiped}
      <span class="digit mono" aria-hidden="true">{index + 1}</span>
    {/if}
  {/if}
</div>

<style>
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px;
    min-height: 32px;
    border-radius: var(--cw-radius-control);
    border: 1px solid transparent;
  }
  .row.selected {
    background: var(--cw-accent-row);
  }
  .row.secret {
    background: var(--cw-secret-bg);
  }
  .row.secret.selected {
    box-shadow: inset 3px 0 0 var(--cw-accent);
  }
  .row.revealed {
    border-color: var(--cw-secret);
  }
  .row.wiped {
    border: 1px dashed var(--cw-expired-border);
    background: transparent;
    color: var(--cw-expired-text);
    animation: wipe 400ms ease-out both;
  }
  @keyframes wipe {
    0% {
      opacity: 1;
      transform: none;
      filter: none;
    }
    60% {
      opacity: 0.2;
      transform: translateY(-6px);
      filter: blur(2px);
    }
    100% {
      opacity: 1;
      transform: none;
      filter: none;
    }
  }
  .thumb {
    width: 28px;
    height: 28px;
    flex: none;
    border-radius: var(--cw-radius-control);
    object-fit: cover;
    background: var(--cw-surface-card);
    border: 1px solid var(--cw-border-window);
  }
  .pin {
    flex: none;
    fill: var(--cw-accent);
    opacity: 0.85;
  }
  .badge,
  .secret-icon {
    width: 28px;
    height: 28px;
    flex: none;
    border-radius: var(--cw-radius-control);
    display: grid;
    place-items: center;
  }
  .badge {
    font-size: 12px;
    font-weight: 700;
    color: var(--cw-badge-text);
  }
  .secret-icon {
    background: var(--cw-secret-icon-bg);
    color: var(--cw-secret);
  }
  .wiped .secret-icon {
    background: transparent;
    color: var(--cw-expired-text);
  }
  .eye {
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
  }
  .body {
    flex: 1;
    min-width: 0;
  }
  .title,
  .meta {
    display: block;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .title {
    font-size: 13.5px;
  }
  .secret .title {
    color: var(--cw-secret);
    letter-spacing: 0.02em;
  }
  .revealed .title {
    color: var(--cw-secret-revealed);
    user-select: none;
  }
  .meta {
    font-size: 12px;
    color: var(--cw-text-subtle);
    margin-top: 2px;
  }
  .secret .meta {
    color: var(--cw-secret-meta);
  }
  .wiped .title,
  .wiped .meta {
    color: var(--cw-expired-text);
  }
  .digit {
    font-size: 12px;
    color: var(--cw-text-subtle);
  }
  .ring {
    flex: none;
    transform: rotate(-90deg);
  }
  .ring circle {
    fill: none;
    stroke-width: 2.5;
  }
  .ring .track {
    stroke: var(--cw-secret-track);
  }
  .ring .progress {
    stroke: var(--cw-secret);
    transition: stroke-dashoffset 1s linear;
  }
  @media (prefers-reduced-motion: reduce) {
    .row.wiped {
      animation: none;
    }
    .ring .progress {
      transition: none;
    }
  }
  @media (forced-colors: active) {
    .row.selected {
      background: Highlight;
      color: HighlightText;
    }
    .row.secret .title {
      color: CanvasText;
    }
  }
</style>
