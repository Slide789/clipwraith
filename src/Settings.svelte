<script lang="ts">
  import { onMount } from 'svelte';
  import {
    deleteStoredHistory,
    getAppInfo,
    getSettings,
    onStatusChanged,
    saveSettings,
    type AppInfo,
    type Settings,
  } from './lib/api';
  import { displayHotkey, hotkeyFromEvent } from './lib/format';
  import GhostMark from './lib/GhostMark.svelte';
  import Toggle from './lib/Toggle.svelte';
  import Segmented from './lib/Segmented.svelte';

  type Page = 'general' | 'hotkeys' | 'secrets' | 'apps' | 'storage' | 'about';
  const PAGES: { id: Page; label: string }[] = [
    { id: 'general', label: 'Allgemein' },
    { id: 'hotkeys', label: 'Hotkeys' },
    { id: 'secrets', label: 'Secrets' },
    { id: 'apps', label: 'Ausgeschlossene Apps' },
    { id: 'storage', label: 'Speicher' },
    { id: 'about', label: 'Über' },
  ];
  const RETENTION = [
    { value: 0, label: 'Unbegrenzt' },
    { value: 1, label: '1 Tag' },
    { value: 7, label: '7 Tage' },
    { value: 30, label: '30 Tage' },
    { value: 90, label: '90 Tage' },
  ];

  let page = $state<Page>('general');
  let settings = $state<Settings | null>(null);
  let info = $state<AppInfo | null>(null);
  let error = $state<string | null>(null);
  let recording = $state(false);
  let newApp = $state('');

  async function load() {
    settings = await getSettings();
    info = await getAppInfo();
  }

  /** Applies a change and saves at once. */
  async function update(change: (s: Settings) => void) {
    if (!settings) return;
    const next = $state.snapshot(settings) as Settings;
    change(next);
    try {
      settings = await saveSettings(next);
      error = null;
    } catch (err) {
      error = String(err);
      settings = await getSettings();
    }
    info = await getAppInfo();
  }

  function recordHotkey(e: KeyboardEvent) {
    if (!recording) return;
    e.preventDefault();
    if (e.key === 'Escape') {
      recording = false;
      return;
    }
    const hk = hotkeyFromEvent(e);
    if (hk) {
      recording = false;
      void update((s) => (s.popupHotkey = hk));
    }
  }

  function addApp() {
    const name = newApp.trim();
    if (!name) return;
    const exe = /\.exe$/i.test(name) ? name : `${name}.exe`;
    newApp = '';
    void update((s) => s.excludedApps.push(exe));
  }

  async function wipe() {
    if (await deleteStoredHistory()) info = await getAppInfo();
  }

  onMount(() => {
    void load();
    const un = onStatusChanged(() => void load());
    return () => void un.then((f) => f());
  });
</script>

<svelte:window onkeydown={recordHotkey} />

<div class="settings">
  <nav aria-label="Bereiche">
    <div class="brand"><GhostMark size={22} /> Clipwraith</div>
    {#each PAGES as p (p.id)}
      <button
        type="button"
        class:active={page === p.id}
        aria-current={page === p.id ? 'page' : undefined}
        onclick={() => (page = p.id)}
      >
        {p.label}
      </button>
    {/each}
  </nav>

  <main>
    {#if error}
      <p class="error" role="alert">{error}</p>
    {/if}
    {#if settings}
      {#if page === 'general'}
        <h1>Allgemein</h1>
        <div class="card">
          <div class="label">
            Mit Windows starten<span>Clipwraith startet beim Anmelden im Tray.</span>
          </div>
          <Toggle
            label="Mit Windows starten"
            checked={settings.autostart}
            onchange={(v) => update((s) => (s.autostart = v))}
          />
        </div>
        <div class="card">
          <div class="label">
            Popup-Position<span>Wo sich der Verlauf öffnet.</span>
          </div>
          <Segmented
            label="Popup-Position"
            value={settings.popupPosition}
            options={[
              { value: 'cursor', label: 'Am Mauszeiger' },
              { value: 'center', label: 'Bildschirmmitte' },
            ]}
            onchange={(v) => update((s) => (s.popupPosition = v as Settings['popupPosition']))}
          />
        </div>
        <div class="card">
          <div class="label">
            Links säubern<span>
              Entfernt Tracking-Parameter wie utm_*, fbclid oder gclid beim Kopieren.
            </span>
          </div>
          <Toggle
            label="Links säubern"
            checked={settings.cleanLinks}
            onchange={(v) => update((s) => (s.cleanLinks = v))}
          />
        </div>
        <div class="card">
          <div class="label">
            Sparmodus<span>
              Schließt das Popup nach 5 Minuten ohne Nutzung ganz. Im Hintergrund braucht Clipwraith
              dann nur wenige MB, das nächste Öffnen dauert aber einen Moment länger.
            </span>
          </div>
          <Toggle
            label="Sparmodus"
            checked={settings.memorySaver}
            onchange={(v) => update((s) => (s.memorySaver = v))}
          />
        </div>
        <div class="card">
          <div class="label">
            Inkognito-Modus<span>Pausiert die Aufzeichnung komplett.</span>
          </div>
          <Toggle
            label="Inkognito-Modus"
            checked={settings.incognito}
            onchange={(v) => update((s) => (s.incognito = v))}
          />
        </div>
      {:else if page === 'hotkeys'}
        <h1>Hotkeys</h1>
        <div class="card">
          <div class="label">
            Verlauf öffnen<span>Klicke auf „Ändern“ und drücke die neue Kombination.</span>
          </div>
          <div class="hotkey">
            <kbd class:recording>
              {recording ? 'Tasten drücken…' : displayHotkey(settings.popupHotkey)}
            </kbd>
            <button type="button" class="secondary" onclick={() => (recording = !recording)}>
              {recording ? 'Abbrechen' : 'Ändern'}
            </button>
          </div>
        </div>
        <h2>Im Popup</h2>
        <dl class="keys">
          <dt>Enter / Umschalt+Enter</dt>
          <dd>Einfügen / als reiner Text einfügen</dd>
          <dt>1 – 9</dt>
          <dd>Eintrag direkt einfügen</dd>
          <dt>Strg+P</dt>
          <dd>Anheften oder lösen</dd>
          <dt>Entf</dt>
          <dd>Eintrag löschen</dd>
          <dt>Strg+E</dt>
          <dd>Quell-App ausschließen</dd>
          <dt>Strg+Tab</dt>
          <dd>Nächster Filter</dd>
          <dt>Alt+J</dt>
          <dd>JSON formatiert einfügen</dd>
          <dt>Alt+B / Alt+Umschalt+B</dt>
          <dd>Base64 kodiert / dekodiert einfügen</dd>
          <dt>Alt+U / Alt+L</dt>
          <dd>In GROSS- / kleinbuchstaben einfügen</dd>
          <dt>Alt+T</dt>
          <dd>Leerzeichen getrimmt einfügen</dd>
          <dt>Leertaste halten</dt>
          <dd>Secret im Klartext zeigen</dd>
          <dt>Strg+B / Strg+K</dt>
          <dd>Secret behalten / kein Secret</dd>
          <dt>Strg+,</dt>
          <dd>Einstellungen</dd>
        </dl>
      {:else if page === 'secrets'}
        <h1>Secrets</h1>
        <div class="card">
          <div class="label">
            Secrets erkennen<span>
              Passwörter, API-Keys, Tokens, Kreditkarten und IBANs werden maskiert und nie
              gespeichert.
            </span>
          </div>
          <Toggle
            label="Secrets erkennen"
            checked={settings.detectSecrets}
            onchange={(v) => update((s) => (s.detectSecrets = v))}
          />
        </div>
        <div class="card">
          <div class="label">
            Aus der Zwischenablage löschen nach<span>
              Nur wenn noch genau dieses Secret in der Zwischenablage ist.
            </span>
          </div>
          <Segmented
            label="Löschen nach"
            value={settings.secretTimeout}
            options={[
              { value: '30s', label: '30 s' },
              { value: '2m', label: '2 min' },
              { value: '5m', label: '5 min' },
              { value: 'never', label: 'Nie' },
            ]}
            onchange={(v) => update((s) => (s.secretTimeout = v as Settings['secretTimeout']))}
          />
        </div>
        <div class="card">
          <div class="label">
            Auch aus dem Windows-Verlauf (Win+V) entfernen<span>
              Wenn der Zwischenablageverlauf von Windows eingeschaltet ist.
            </span>
          </div>
          <Toggle
            label="Aus Win+V entfernen"
            checked={settings.removeFromWindowsHistory}
            onchange={(v) => update((s) => (s.removeFromWindowsHistory = v))}
          />
        </div>
        <div class="card">
          <div class="label">
            Benachrichtigung<span>Mit den Buttons „Behalten“ und „Kein Secret“.</span>
          </div>
          <Toggle
            label="Benachrichtigung bei Secrets"
            checked={settings.notifyOnSecret}
            onchange={(v) => update((s) => (s.notifyOnSecret = v))}
          />
        </div>
      {:else if page === 'apps'}
        <h1>Ausgeschlossene Apps</h1>
        <p class="intro">Kopien aus diesen Programmen werden komplett ignoriert.</p>
        <form
          class="add"
          onsubmit={(e) => {
            e.preventDefault();
            addApp();
          }}
        >
          <input
            bind:value={newApp}
            placeholder="z. B. KeePassXC.exe"
            aria-label="Programmname"
            spellcheck="false"
          />
          <button type="submit" class="secondary">Hinzufügen</button>
        </form>
        {#if settings.excludedApps.length === 0}
          <p class="empty">
            Keine Apps ausgeschlossen. Im Popup schließt Strg+E die Quell-App aus.
          </p>
        {:else}
          <ul class="apps">
            {#each settings.excludedApps as a (a)}
              <li>
                <span class="mono">{a}</span>
                <button
                  type="button"
                  class="secondary"
                  aria-label="{a} entfernen"
                  onclick={() =>
                    update((s) => (s.excludedApps = s.excludedApps.filter((x) => x !== a)))}
                >
                  Entfernen
                </button>
              </li>
            {/each}
          </ul>
        {/if}
      {:else if page === 'storage'}
        <h1>Speicher</h1>
        <div class="card">
          <div class="label">
            Historie speichern<span>
              Verschlüsselt, an dein Windows-Konto gebunden. Secrets werden nie gespeichert.
            </span>
          </div>
          <Toggle
            label="Historie speichern"
            checked={settings.saveHistory}
            onchange={(v) => update((s) => (s.saveHistory = v))}
          />
        </div>
        <div class="card">
          <div class="label">Anzahl Einträge<span>Angeheftete zählen mit, bleiben aber.</span></div>
          <input
            class="num"
            type="number"
            min="10"
            max="5000"
            step="10"
            value={settings.maxEntries}
            aria-label="Anzahl Einträge"
            onchange={(e) => update((s) => (s.maxEntries = Number(e.currentTarget.value)))}
          />
        </div>
        <div class="card">
          <div class="label">Aufbewahren<span>Ältere Einträge werden entfernt.</span></div>
          <select
            aria-label="Aufbewahren"
            value={settings.retentionDays}
            onchange={(e) => update((s) => (s.retentionDays = Number(e.currentTarget.value)))}
          >
            {#each RETENTION as r (r.value)}
              <option value={r.value}>{r.label}</option>
            {/each}
          </select>
        </div>
        <div class="card">
          <div class="label">Bilder aufzeichnen</div>
          <Toggle
            label="Bilder aufzeichnen"
            checked={settings.recordImages}
            onchange={(v) => update((s) => (s.recordImages = v))}
          />
        </div>
        <div class="card">
          <div class="label">Dateien aufzeichnen<span>Gespeichert werden nur die Pfade.</span></div>
          <Toggle
            label="Dateien aufzeichnen"
            checked={settings.recordFiles}
            onchange={(v) => update((s) => (s.recordFiles = v))}
          />
        </div>
        <div class="card">
          <div class="label">
            Größenlimit<span>Größere Inhalte werden nicht aufgezeichnet.</span>
          </div>
          <div class="limits">
            <label>
              Text <input
                class="num"
                type="number"
                min="1"
                max="64"
                value={settings.maxTextMb}
                onchange={(e) => update((s) => (s.maxTextMb = Number(e.currentTarget.value)))}
              /> MB
            </label>
            <label>
              Bild <input
                class="num"
                type="number"
                min="1"
                max="64"
                value={settings.maxImageMb}
                onchange={(e) => update((s) => (s.maxImageMb = Number(e.currentTarget.value)))}
              /> MB
            </label>
          </div>
        </div>
        <div class="card">
          <div class="label">
            Gespeicherte Historie löschen<span class="mono path">
              {info?.dataDir ?? 'Kein Speicherort'}{info?.stored ? '' : ' (nicht aktiv)'}
            </span>
          </div>
          <button type="button" class="danger" onclick={() => void wipe()}>Alles löschen…</button>
        </div>
      {:else}
        <h1>Über</h1>
        <div class="about">
          <GhostMark size={48} />
          <div>
            <strong>Clipwraith</strong>
            <span>Version {info?.version ?? '–'} · MIT-Lizenz</span>
          </div>
        </div>
        <h2>Was Clipwraith nie speichert</h2>
        <ul class="privacy">
          <li>Secrets: nur im Arbeitsspeicher, maskiert, nie auf der Platte, nie im Log.</li>
          <li>Inhalte, die Passwortmanager als privat markieren.</li>
          <li>Kopien aus ausgeschlossenen Apps und im Inkognito-Modus.</li>
          <li>Keine Netzwerkverbindungen, keine Telemetrie.</li>
        </ul>
        <p class="path mono">Einstellungen: {info?.settingsFile ?? '–'}</p>
      {/if}
    {/if}
  </main>
</div>

<style>
  .settings {
    display: grid;
    grid-template-columns: 190px 1fr;
    height: 100%;
    background: var(--cw-surface-window-solid);
    user-select: none;
  }
  nav {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 16px 8px;
    background: var(--cw-surface-nav);
    border-right: 1px solid var(--cw-border-window);
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 10px 16px;
    font-weight: 600;
    color: var(--cw-accent);
  }
  .brand :global(svg) {
    color: var(--cw-accent);
  }
  nav button {
    position: relative;
    text-align: left;
    padding: 8px 12px;
    border: 0;
    border-radius: var(--cw-radius-control);
    background: none;
    color: var(--cw-text-secondary);
    cursor: pointer;
  }
  nav button:hover {
    background: var(--cw-surface-hover);
  }
  nav button.active {
    background: var(--cw-surface-hover);
    color: var(--cw-text-primary);
  }
  nav button.active::before {
    content: '';
    position: absolute;
    left: 0;
    top: 8px;
    bottom: 8px;
    width: 3px;
    border-radius: 2px;
    background: var(--cw-accent);
  }
  main {
    overflow-y: auto;
    padding: 24px 32px;
  }
  h1 {
    margin: 0 0 16px;
    font-family: var(--cw-font-display);
    font-size: 22px;
    font-weight: 600;
  }
  h2 {
    margin: 24px 0 8px;
    font-size: 12px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    color: var(--cw-text-muted);
  }
  .card {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 12px 16px;
    margin-bottom: 6px;
    border-radius: var(--cw-radius-control);
    background: var(--cw-surface-card);
    border: 1px solid var(--cw-border-window);
  }
  .label {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .label span {
    font-size: 12px;
    color: var(--cw-text-subtle);
  }
  .intro,
  .empty {
    color: var(--cw-text-secondary);
  }
  .empty {
    font-size: 13px;
    color: var(--cw-text-subtle);
  }
  .error {
    padding: 8px 12px;
    border-radius: var(--cw-radius-control);
    border: 1px solid var(--cw-danger);
    color: var(--cw-danger);
  }
  button.secondary,
  button.danger {
    height: 32px;
    padding: 0 12px;
    border-radius: var(--cw-radius-control);
    border: 1px solid var(--cw-border-control);
    background: var(--cw-surface-button);
    cursor: pointer;
    white-space: nowrap;
  }
  button.danger {
    color: var(--cw-danger);
  }
  input,
  select {
    height: 32px;
    padding: 0 10px;
    border-radius: var(--cw-radius-control);
    border: 1px solid var(--cw-border-control);
    background: var(--cw-surface-input);
    color: var(--cw-text-primary);
    user-select: text;
  }
  input.num {
    width: 80px;
  }
  .limits {
    display: flex;
    gap: 12px;
    font-size: 13px;
    color: var(--cw-text-secondary);
  }
  .hotkey {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  kbd {
    min-width: 140px;
    padding: 6px 10px;
    border-radius: var(--cw-radius-control);
    border: 1px solid var(--cw-border-control);
    font-family: var(--cw-font-mono);
    font-size: 13px;
    text-align: center;
  }
  kbd.recording {
    border-color: var(--cw-accent);
    color: var(--cw-accent);
  }
  .keys {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 6px 16px;
    margin: 0;
    font-size: 13px;
  }
  .keys dt {
    font-family: var(--cw-font-mono);
    color: var(--cw-text-secondary);
  }
  .keys dd {
    margin: 0;
    color: var(--cw-text-muted);
  }
  .add {
    display: flex;
    gap: 8px;
    margin-bottom: 12px;
  }
  .add input {
    flex: 1;
  }
  .apps {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .apps li {
    display: flex;
    justify-content: space-between;
    align-items: center;
    padding: 8px 12px;
    margin-bottom: 4px;
    border-radius: var(--cw-radius-control);
    background: var(--cw-surface-card);
  }
  .path {
    font-size: 11.5px;
    word-break: break-all;
    color: var(--cw-text-subtle);
  }
  .about {
    display: flex;
    gap: 16px;
    align-items: center;
    color: var(--cw-accent);
  }
  .about div {
    display: flex;
    flex-direction: column;
    color: var(--cw-text-primary);
  }
  .about span {
    font-size: 13px;
    color: var(--cw-text-muted);
  }
  .privacy {
    margin: 0;
    padding-left: 18px;
    color: var(--cw-text-secondary);
    line-height: 1.7;
  }
</style>
