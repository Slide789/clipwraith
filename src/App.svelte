<script lang="ts">
  import { onMount, tick } from 'svelte';
  import {
    deleteEntry,
    excludeSourceApp,
    getStatus,
    hidePopup,
    keepSecret,
    markNotSecret,
    onHistoryChanged,
    onPopupShown,
    onStatusChanged,
    pasteEntry,
    revealSecret,
    searchHistory,
    setIncognito,
    type EntryView,
    type Filter,
    type Status,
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

  let status = $state<Status>({ incognito: false, detectSecrets: true });
  /** Secret shown in plain text while held (max 5 s). */
  let revealed = $state<{ id: number; text: string } | null>(null);
  let revealTimer: ReturnType<typeof setTimeout> | undefined;
  const REVEAL_MAX_MS = 5000;

  let requestSeq = 0;

  const selectedEntry = $derived(entries[selected]);
  const selectedSecret = $derived(
    selectedEntry?.secret && !selectedEntry.secret.wiped ? selectedEntry : undefined,
  );

  async function startReveal(id: number) {
    try {
      const text = await revealSecret(id);
      revealed = { id, text };
      clearTimeout(revealTimer);
      revealTimer = setTimeout(endReveal, REVEAL_MAX_MS);
    } catch {
      revealed = null;
    }
  }

  function endReveal() {
    clearTimeout(revealTimer);
    revealed = null;
  }

  async function keep(id: number) {
    await keepSecret(id);
    await refresh(id);
  }

  async function notSecret(id: number) {
    endReveal();
    await markNotSecret(id);
    await refresh(id);
  }

  async function excludeSelectedApp() {
    const entry = entries[selected];
    if (!entry?.sourceApp) return;
    await excludeSourceApp(entry.id);
    await refresh();
  }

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
    if (!entry || entry.secret?.wiped) return;
    endReveal();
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
    // Hold Space on a selected secret to show it (search box empty).
    if (e.key === ' ' && query === '' && selectedSecret) {
      e.preventDefault();
      if (!e.repeat && revealed === null) void startReveal(selectedSecret.id);
      return;
    }
    if (e.ctrlKey && !e.altKey && selectedSecret) {
      const k = e.key.toLowerCase();
      if (k === 'b') {
        e.preventDefault();
        void keep(selectedSecret.id);
        return;
      }
      if (k === 'k') {
        e.preventDefault();
        void notSecret(selectedSecret.id);
        return;
      }
    }
    if (e.ctrlKey && !e.altKey && e.key.toLowerCase() === 'e') {
      e.preventDefault();
      void excludeSelectedApp();
      return;
    }
    if (revealed !== null && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) endReveal();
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

  function onKeyup(e: KeyboardEvent) {
    if (e.key === ' ') endReveal();
  }

  async function onShown() {
    endReveal();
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
      onStatusChanged((s) => (status = s)),
    ];
    void refresh();
    void getStatus().then((s) => (status = s));
    // Every second, so secret countdowns tick.
    const timer = setInterval(() => (now = Date.now()), 1000);
    const blur = () => endReveal();
    window.addEventListener('blur', blur);
    return () => {
      clearInterval(timer);
      window.removeEventListener('blur', blur);
      endReveal();
      for (const u of unlisten) void u.then((fn) => fn());
    };
  });

  const activeId = $derived.by(() => {
    const entry = entries[selected];
    return entry ? `cw-row-${entry.id}` : undefined;
  });
</script>

<svelte:window onkeydown={onKeydown} onkeyup={onKeyup} />

<main class="popup" class:opening>
  {#if status.incognito}
    <div class="incognito" role="status">
      <GhostMark size={14} />
      <span>Inkognito – Aufzeichnung pausiert</span>
      <button type="button" tabindex="-1" onclick={() => void setIncognito(false)}>
        Fortsetzen
      </button>
    </div>
  {/if}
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
        revealed={revealed?.id === entry.id ? revealed.text : null}
        onholdstart={() => void startReveal(entry.id)}
        onholdend={endReveal}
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
    {#if selectedSecret}
      {@const id = selectedSecret.id}
      <span><kbd>Leertaste</kbd> halten: Anzeigen</span>
      {#if !selectedSecret.secret?.kept && selectedSecret.secret?.expiresAtMs !== null}
        <button type="button" tabindex="-1" onclick={() => void keep(id)}>
          <kbd>Strg+B</kbd> Behalten
        </button>
      {/if}
      <button type="button" tabindex="-1" onclick={() => void notSecret(id)}>
        <kbd>Strg+K</kbd> Kein Secret
      </button>
    {:else}
      <span><kbd>↑↓</kbd> Auswählen</span>
      <span><kbd>Enter</kbd> Einfügen</span>
      <span><kbd>Entf</kbd> Löschen</span>
      <span><kbd>Esc</kbd> Schließen</span>
    {/if}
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
  .incognito {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 7px 12px;
    font-size: 12px;
    color: var(--cw-text-secondary);
    border-bottom: 1px dashed var(--cw-border-chip);
  }
  .incognito :global(svg) {
    color: var(--cw-accent);
    opacity: 0.75;
  }
  .incognito span {
    flex: 1;
  }
  .incognito button {
    height: 24px;
    padding: 0 8px;
    border-radius: var(--cw-radius-control);
    border: 1px solid var(--cw-border-control);
    background: var(--cw-surface-button);
    color: var(--cw-text-primary);
    font-size: 12px;
    cursor: pointer;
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
  footer button {
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    cursor: pointer;
  }
  footer button:hover,
  footer button:hover kbd {
    color: var(--cw-secret);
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
