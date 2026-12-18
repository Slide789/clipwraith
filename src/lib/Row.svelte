<script lang="ts">
  import type { EntryView } from './api';
  import { appName, badgeColor, badgeInitial, relativeTime, typeLabel } from './format';

  let {
    entry,
    index,
    selected,
    now,
    onselect,
    onactivate,
  }: {
    entry: EntryView;
    index: number;
    selected: boolean;
    now: number;
    onselect: () => void;
    onactivate: (plainText: boolean) => void;
  } = $props();

  const app = $derived(appName(entry.sourceApp));
  const meta = $derived(
    [typeLabel(entry), app, relativeTime(entry.copiedAtMs, now)].filter(Boolean).join(' · '),
  );
  const mono = $derived(entry.looksLikeCode || entry.kind === 'link');
</script>

<div
  id="cw-row-{entry.id}"
  class="row"
  class:selected
  role="option"
  aria-selected={selected}
  tabindex="-1"
  onmousemove={onselect}
  onclick={(e) => onactivate(e.shiftKey)}
  onkeydown={() => {}}
>
  <span class="badge" style:background={badgeColor(app)} aria-hidden="true">
    {badgeInitial(app)}
  </span>
  <span class="body">
    <span class="title" class:mono>{entry.title}</span>
    <span class="meta">{meta}</span>
  </span>
  {#if index < 9}
    <span class="digit mono" aria-hidden="true">{index + 1}</span>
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
  }
  .row.selected {
    background: var(--cw-accent-row);
  }
  .badge {
    width: 28px;
    height: 28px;
    flex: none;
    border-radius: var(--cw-radius-control);
    display: grid;
    place-items: center;
    font-size: 12px;
    font-weight: 700;
    color: var(--cw-badge-text);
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
  .meta {
    font-size: 12px;
    color: var(--cw-text-subtle);
    margin-top: 2px;
  }
  .digit {
    font-size: 12px;
    color: var(--cw-text-subtle);
  }
  @media (forced-colors: active) {
    .row.selected {
      background: Highlight;
      color: HighlightText;
    }
  }
</style>
