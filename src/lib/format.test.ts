import { describe, expect, it } from 'vitest';
import { appName, badgeColor, badgeInitial, relativeTime, typeLabel } from './format';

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
  });
});
