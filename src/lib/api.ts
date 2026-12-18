import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

export type EntryKind = 'text' | 'link';
export type Filter = 'all' | 'text' | 'links';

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
