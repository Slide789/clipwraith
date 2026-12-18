import { describe, expect, it } from 'vitest';
import {
  appName,
  badgeColor,
  badgeInitial,
  countdown,
  displayHotkey,
  hotkeyFromEvent,
  relativeTime,
  remainingFraction,
  secretMeta,
  typeLabel,
} from './format';

describe('relativeTime', () => {
  const now = 1_700_000_000_000;
  it.each([
    [0, 'gerade eben'],
    [44_000, 'gerade eben'],
    [60_000, 'vor 1 Min.'],
    [59 * 60_000, 'vor 59 Min.'],
    [2 * 3_600_000, 'vor 2 Std.'],
    [26 * 3_600_000, 'gestern'],
    [3 * 86_400_000, 'vor 3 Tagen'],
  ])('%i ms ago -> %s', (ago, expected) => {
    expect(relativeTime(now - ago, now)).toBe(expected);
  });

  it('treats future timestamps as now', () => {
    expect(relativeTime(now + 5000, now)).toBe('gerade eben');
  });
});

describe('appName', () => {
  it('maps known executables', () => {
    expect(appName('Code.exe')).toBe('VS Code');
    expect(appName('WindowsTerminal.exe')).toBe('Windows Terminal');
  });
  it('strips .exe from unknown ones', () => {
    expect(appName('KeePassXC.exe')).toBe('KeePassXC');
  });
  it('handles missing names', () => {
    expect(appName(null)).toBeNull();
  });
});

describe('badges', () => {
  it('is stable and from the palette', () => {
    expect(badgeColor('Chrome')).toBe(badgeColor('chrome'));
    expect(badgeColor(null)).toMatch(/^#[0-9A-F]{6}$/);
  });
  it('uses the first letter', () => {
    expect(badgeInitial('VS Code')).toBe('V');
    expect(badgeInitial(null)).toBe('?');
  });
});

describe('typeLabel', () => {
  it('labels kinds', () => {
    expect(typeLabel({ kind: 'link', looksLikeCode: false, lineCount: 1 })).toBe('Link');
    expect(typeLabel({ kind: 'text', looksLikeCode: true, lineCount: 1 })).toBe('Code');
    expect(typeLabel({ kind: 'text', looksLikeCode: false, lineCount: 3 })).toBe('Text, 3 Zeilen');
    expect(typeLabel({ kind: 'image', looksLikeCode: false, lineCount: 1 })).toBe('Bild');
    expect(typeLabel({ kind: 'files', looksLikeCode: false, lineCount: 1, fileCount: 1 })).toBe(
      'Datei',
    );
    expect(typeLabel({ kind: 'files', looksLikeCode: false, lineCount: 1, fileCount: 3 })).toBe(
      '3 Dateien',
    );
  });
});

describe('secret helpers', () => {
  const now = 1_700_000_000_000;
  it('formats the countdown', () => {
    expect(countdown(now + 120_000, now)).toBe('2:00');
    expect(countdown(now + 61_500, now)).toBe('1:02');
    expect(countdown(now - 5, now)).toBe('0:00');
  });
  it('computes the remaining fraction', () => {
    expect(remainingFraction(now, now + 100, now)).toBe(1);
    expect(remainingFraction(now, now + 100, now + 50)).toBe(0.5);
    expect(remainingFraction(now, now + 100, now + 500)).toBe(0);
    expect(remainingFraction(now, now, now)).toBe(0);
  });
  it('builds the meta line', () => {
    const base = { label: 'GitHub-Token', kept: false, wiped: false };
    expect(secretMeta({ ...base, expiresAtMs: now + 102_000 }, now)).toBe(
      'GitHub-Token · löscht in 1:42',
    );
    expect(secretMeta({ ...base, expiresAtMs: null, kept: true }, now)).toBe(
      'GitHub-Token · behalten',
    );
    expect(secretMeta({ ...base, expiresAtMs: null }, now)).toBe(
      'GitHub-Token · wird nie gespeichert',
    );
    expect(secretMeta({ ...base, expiresAtMs: now, wiped: true }, now)).toBe('verweht · gelöscht');
  });
});

describe('hotkeys', () => {
  const ev = (key: string, code: string, mods: Partial<Record<string, boolean>> = {}) => ({
    key,
    code,
    ctrlKey: false,
    shiftKey: false,
    altKey: false,
    metaKey: false,
    ...mods,
  });
  it('displays German names', () => {
    expect(displayHotkey('ctrl+shift+v')).toBe('Strg+Umschalt+V');
    expect(displayHotkey('alt+space')).toBe('Alt+Leertaste');
  });
  it('builds hotkeys from key events', () => {
    expect(hotkeyFromEvent(ev('V', 'KeyV', { ctrlKey: true, shiftKey: true }))).toBe(
      'ctrl+shift+v',
    );
    expect(hotkeyFromEvent(ev('1', 'Digit1', { altKey: true }))).toBe('alt+1');
    expect(hotkeyFromEvent(ev('v', 'KeyV'))).toBeNull();
    expect(hotkeyFromEvent(ev('Shift', 'ShiftLeft', { shiftKey: true }))).toBeNull();
  });
});
