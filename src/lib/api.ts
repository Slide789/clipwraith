import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

export type EntryKind = 'text' | 'link' | 'image' | 'files';
export type Filter = 'all' | 'text' | 'images' | 'links' | 'files' | 'pinned';
export type Transform = 'formatJson' | 'base64Encode' | 'base64Decode' | 'upper' | 'lower' | 'trim';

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
  pinned: boolean;
  /** `data:` URL of the image preview. */
  thumbnail: string | null;
  imageWidth: number | null;
  imageHeight: number | null;
  fileCount: number;
}

export type SecretTimeout = '30s' | '2m' | '5m' | 'never';
export type PopupPosition = 'cursor' | 'center';

/** `Settings` in the Rust core (settings.json). */
export interface Settings {
  popupHotkey: string;
  popupPosition: PopupPosition;
  autostart: boolean;
  cleanLinks: boolean;
  memorySaver: boolean;
  saveHistory: boolean;
  maxEntries: number;
  maxTextMb: number;
  maxImageMb: number;
  retentionDays: number;
  recordImages: boolean;
  recordFiles: boolean;
  detectSecrets: boolean;
  secretTimeout: SecretTimeout;
  removeFromWindowsHistory: boolean;
  notifyOnSecret: boolean;
  incognito: boolean;
  excludedApps: string[];
}

export interface AppInfo {
  version: string;
  dataDir: string | null;
  settingsFile: string | null;
  stored: boolean;
  entryCount: number;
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

export const onPopupHidden = (cb: () => void): Promise<UnlistenFn> => listen('popup-hidden', cb);

/** Tells the app that the popup's listeners are ready. True if the popup is
 * already visible (created just now by the memory saver and shown while the
 * page was still loading). */
export const popupReady = () => invoke<boolean>('popup_ready');

export const revealSecret = (id: number) => invoke<string>('reveal_secret', { id });

export const keepSecret = (id: number) => invoke<boolean>('keep_secret', { id });

export const markNotSecret = (id: number) => invoke<boolean>('mark_not_secret', { id });

export const excludeSourceApp = (id: number) => invoke<string | null>('exclude_source_app', { id });

export const getStatus = () => invoke<Status>('get_status');

export const setIncognito = (on: boolean) => invoke<void>('set_incognito', { on });

export const onStatusChanged = (cb: (s: Status) => void): Promise<UnlistenFn> =>
  listen<Status>('status-changed', (e) => cb(e.payload));

export const togglePin = (id: number) => invoke<boolean | null>('toggle_pin', { id });

export const pasteTransformed = (id: number, transform: Transform) =>
  invoke<void>('paste_transformed', { id, transform });

export const getSettings = () => invoke<Settings>('get_settings');

export const saveSettings = (settings: Settings) => invoke<Settings>('save_settings', { settings });

export const getAppInfo = () => invoke<AppInfo>('get_app_info');

export const openSettings = () => invoke<void>('open_settings');

export const deleteStoredHistory = () => invoke<boolean>('delete_stored_history');
