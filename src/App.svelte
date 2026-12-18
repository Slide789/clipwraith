<script lang="ts">
  import { onMount, tick } from 'svelte';
  import {
    deleteEntry,
    hidePopup,
    onHistoryChanged,
    onPopupShown,
    pasteEntry,
    searchHistory,
    type EntryView,
    type Filter,
  } from './lib/api';
  import GhostMark from './lib/GhostMark.svelte';
  import Row from './lib/Row.svelte';

  const FILTERS: { id: Filter; label: string }[] = [
    { id: 'all', label: 'Alle' },
    { id: 'text', label: 'Text' },
    { id: 'links', label: 'Links' },
  ];

  let query = $state('');
  let filter = $state<Filter>('all');
  let entries = $state<EntryView[]>([]);
  let selected = $state(0);
  let now = $state(Date.now());
  let opening = $state(false);
  let input: HTMLInputElement | undefined = $state();
  let list: HTMLDivElement | undefined = $state();

  let requestSeq = 0;

  /** Reloads the list; keeps the selected entry selected when it still exists. */
  async function refresh(keepId?: number) {
    const seq = ++requestSeq;
    const result = await searchHistory(query, filter);
    if (seq !== requestSeq) return; // a newer search is already running
    entries = result;
    now = Date.now();
    const idx = keepId === undefined ? -1 : result.findIndex((e) => e.id === keepId);
    selected = idx >= 0 ? idx : 0;
  }

  function select(index: number) {
    if (entries.length === 0) return;
    selected = Math.max(0, Math.min(entries.length - 1, index));
    void tick().then(() => {
      const id = entries[selected]?.id;
      if (id !== undefined) {
        document.getElementById(`cw-row-${id}`)?.scrollIntoView({ block: 'nearest' });
      }
    });
  }

  async function activate(index: number, plainText: boolean) {
    const entry = entries[index];
    if (!entry) return;
    try {
      await pasteEntry(entry.id, plainText);
    } catch (err) {
      console.error('paste failed', err);
    }
  }

  async function removeSelected() {
    const entry = entries[selected];
    if (!entry) return;
    const nextId = entries[selected + 1]?.id ?? entries[selected - 1]?.id;
    await deleteEntry(entry.id);
    await refresh(nextId);
  }

  function setFilter(next: Filter) {
    filter = next;
    void refresh();
    input?.focus();
  }

  function cycleFilter(step: number) {
    const i = FILTERS.findIndex((f) => f.id === filter);
    const next = FILTERS[(i + step + FILTERS.length) % FILTERS.length];
    if (next) setFilter(next.id);
  }

  function onKeydown(e: KeyboardEvent) {
    switch (e.key) {
      case 'ArrowDown':
        e.preventDefault();
        select(selected + 1);
        return;
      case 'ArrowUp':
        e.preventDefault();
        select(selected - 1);
        return;
      case 'PageDown':
        e.preventDefault();
        select(selected + 7);
        return;
      case 'PageUp':
        e.preventDefault();
        select(selected - 7);
        return;
      case 'Enter':
        e.preventDefault();
        void activate(selected, e.shiftKey);
        return;
      case 'Escape':
        e.preventDefault();
        void hidePopup();
        return;
      case 'Tab':
        if (e.ctrlKey) {
          e.preventDefault();
          cycleFilter(e.shiftKey ? -1 : 1);
        }
        return;
      case 'Delete': {
        // Del removes the entry unless it would delete text in the search box.
        const caretAtEnd = !input || input.selectionStart === query.length;
        if (caretAtEnd && input?.selectionStart === input?.selectionEnd) {
          e.preventDefault();
          void removeSelected();
        }
        return;
      }
    }
    // 1-9 paste directly while the search box is empty.
    if (query === '' && !e.ctrlKey && !e.altKey && !e.metaKey && /^[1-9]$/.test(e.key)) {
      e.preventDefault();
      void activate(Number(e.key) - 1, e.shiftKey);
    }
  }

  async function onShown() {
    query = '';
    filter = 'all';
    opening = false;
    await refresh();
    await tick();
    list?.scrollTo({ top: 0 });
    opening = true;
    input?.focus();
  }

  onMount(() => {
    const unlisten = [
      onHistoryChanged(() => void refresh(entries[selected]?.id)),
      onPopupShown(() => void onShown()),
    ];
    void refresh();
    const timer = setInterval(() => (now = Date.now()), 30_000);
    return () => {
      clearInterval(timer);
      for (const u of unlisten) void u.then((fn) => fn());
    };
  });

  const activeId = $derived.by(() => {
    const entry = entries[selected];
    return entry ? `cw-row-${entry.id}` : undefined;
  });
</script>

<svelte:window onkeydown={onKeydown} />

<main class="popup" class:opening>
  <header>
    <label class="search">
      <svg width="16" height="16" viewBox="0 0 24 24" aria-hidden="true">
        <circle cx="11" cy="11" r="7" />
        <path d="m20 20-3.5-3.5" />
      </svg>
      <input
        bind:this={input}
        bind:value={query}
        oninput={() => void refresh()}
        type="text"
        placeholder="Suchen…"
        aria-label="Verlauf durchsuchen"
        role="combobox"
        aria-expanded="true"
        aria-controls="cw-list"
        aria-activedescendant={activeId}
        autocomplete="off"
        spellcheck="false"
      />
    </label>
    <div class="chips" role="group" aria-label="Filter">
      {#each FILTERS as f (f.id)}
        <button
          type="button"
          class="chip"
          aria-pressed={filter === f.id}
          tabindex="-1"
          onclick={() => setFilter(f.id)}
        >
          {f.label}
        </button>
      {/each}
    </div>
  </header>

  <div class="list" id="cw-list" role="listbox" aria-label="Verlauf" bind:this={list}>
    {#each entries as entry, i (entry.id)}
      <Row
        {entry}
        index={i}
        selected={i === selected}
        {now}
        onselect={() => (selected = i)}
        onactivate={(plain) => void activate(i, plain)}
      />
    {:else}
      <div class="empty">
        <GhostMark size={40} />
        {#if query || filter !== 'all'}
          <p>Keine Treffer</p>
        {:else}
          <p>Noch nichts kopiert</p>
          <span>Kopierter Text erscheint hier.</span>
        {/if}
      </div>
    {/each}
  </div>

  <footer>
    <span><kbd>↑↓</kbd> Auswählen</span>
    <span><kbd>Enter</kbd> Einfügen</span>
    <span><kbd>Entf</kbd> Löschen</span>
    <span><kbd>Esc</kbd> Schließen</span>
  </footer>
</main>

<style>
  .popup {
    height: 100%;
    display: flex;
    flex-direction: column;
    /* Windows 11 draws the border, shadow and rounded corners of the
       borderless window (DWM), so the page itself stays rectangular. */
    background: var(--cw-surface-window);
    overflow: hidden;
  }
  .popup.opening {
    animation: open var(--cw-motion-fast) ease-out;
  }
  @keyframes open {
    from {
      opacity: 0;
      transform: translateY(4px);
    }
  }

  header {
    padding: 12px 12px 8px;
  }
  .search {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 36px;
    padding: 0 10px;
    background: var(--cw-surface-input);
    border: 1px solid var(--cw-border-control);
    border-bottom: 2px solid var(--cw-accent);
    border-radius: var(--cw-radius-control);
  }
  .search svg {
    flex: none;
    fill: none;
    stroke: var(--cw-text-muted);
    stroke-width: 2;
  }
  .search input {
    flex: 1;
    min-width: 0;
    background: none;
    border: 0;
    outline: 0;
    user-select: text;
  }
  .search input::placeholder {
    color: var(--cw-text-subtle);
  }

  .chips {
    display: flex;
    gap: 5px;
    margin-top: 10px;
    flex-wrap: wrap;
  }
  .chip {
    height: 26px;
    padding: 0 8px;
    border-radius: var(--cw-radius-pill);
    font-size: 12px;
    border: 1px solid var(--cw-border-chip);
    background: transparent;
    color: var(--cw-text-secondary);
    cursor: pointer;
    transition:
      background-color var(--cw-motion-fast),
      color var(--cw-motion-fast),
      border-color var(--cw-motion-fast);
  }
  .chip[aria-pressed='true'] {
    border-color: var(--cw-accent);
    background: var(--cw-accent-soft);
    color: var(--cw-accent);
  }

  .list {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 4px 6px 6px;
    scrollbar-width: thin;
    scrollbar-color: var(--cw-border-control) transparent;
  }

  .empty {
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    color: var(--cw-text-muted);
    text-align: center;
  }
  .empty :global(svg) {
    color: var(--cw-accent);
    opacity: 0.7;
    margin-bottom: 6px;
  }
  .empty p {
    margin: 0;
    color: var(--cw-text-secondary);
  }
  .empty span {
    font-size: 12px;
  }

  footer {
    display: flex;
    gap: 12px;
    padding: 8px 12px;
    border-top: 1px solid var(--cw-border-window);
    font-size: 11.5px;
    color: var(--cw-text-subtle);
    white-space: nowrap;
  }
  kbd {
    font-family: inherit;
    color: var(--cw-text-muted);
  }

  @media (forced-colors: active) {
    .popup {
      background: Canvas;
      border-color: CanvasText;
    }
  }
</style>
