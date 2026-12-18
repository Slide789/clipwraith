import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

export type EntryKind = 'text' | 'link';
export type Filter = 'all' | 'text' | 'links';

/** Secret part of a row (`SecretView`). Never contains the secret itself. */
export interface SecretView {
  kind: string;
  label: string;
  detectedAtMs: number;
  /** When the secret is wiped; null = never (timeout "Nie" or kept). */
  expiresAtMs: number | null;
  kept: boolean;
  wiped: boolean;
}

export interface Status {
  incognito: boolean;
  detectSecrets: boolean;
}

/** One history row as sent by the Rust side (`EntryView`). */
export interface EntryView {
  id: number;
  title: string;
  kind: EntryKind;
  sourceApp: string | null;
  copiedAtMs: number;
  lineCount: number;
  charCount: number;
  looksLikeCode: boolean;
  secret: SecretView | null;
}

export const searchHistory = (query: string, filter: Filter) =>
  invoke<EntryView[]>('search_history', { query, filter });

export const pasteEntry = (id: number, plainText: boolean) =>
  invoke<void>('paste_entry', { id, plainText });

export const deleteEntry = (id: number) => invoke<void>('delete_entry', { id });

export const hidePopup = () => invoke<void>('hide_popup');

export const onHistoryChanged = (cb: () => void): Promise<UnlistenFn> =>
  listen('history-changed', cb);

export const onPopupShown = (cb: () => void): Promise<UnlistenFn> => listen('popup-shown', cb);

export const revealSecret = (id: number) => invoke<string>('reveal_secret', { id });

export const keepSecret = (id: number) => invoke<boolean>('keep_secret', { id });

export const markNotSecret = (id: number) => invoke<boolean>('mark_not_secret', { id });

export const excludeSourceApp = (id: number) => invoke<string | null>('exclude_source_app', { id });

export const getStatus = () => invoke<Status>('get_status');

export const setIncognito = (on: boolean) => invoke<void>('set_incognito', { on });

export const onStatusChanged = (cb: (s: Status) => void): Promise<UnlistenFn> =>
  listen<Status>('status-changed', (e) => cb(e.payload));
