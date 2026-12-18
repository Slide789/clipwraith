/** German relative time for the meta line, e.g. "vor 3 Min.". */
export function relativeTime(thenMs: number, nowMs: number): string {
  const seconds = Math.max(0, Math.floor((nowMs - thenMs) / 1000));
  if (seconds < 45) return 'gerade eben';
  const minutes = Math.round(seconds / 60);
  if (minutes < 60) return `vor ${minutes} Min.`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `vor ${hours} Std.`;
  const days = Math.floor(hours / 24);
  if (days === 1) return 'gestern';
  return `vor ${days} Tagen`;
}

const KNOWN_APPS: Record<string, string> = {
  code: 'VS Code',
  windowsterminal: 'Windows Terminal',
  cmd: 'Eingabeaufforderung',
  powershell: 'PowerShell',
  pwsh: 'PowerShell',
  chrome: 'Chrome',
  msedge: 'Edge',
  firefox: 'Firefox',
  brave: 'Brave',
  notepad: 'Editor',
  explorer: 'Explorer',
  winword: 'Word',
  excel: 'Excel',
  powerpnt: 'PowerPoint',
  outlook: 'Outlook',
  olk: 'Outlook',
  'ms-teams': 'Teams',
  teams: 'Teams',
  slack: 'Slack',
  discord: 'Discord',
  obsidian: 'Obsidian',
  idea64: 'IntelliJ IDEA',
  devenv: 'Visual Studio',
};

/** Friendly app name from an executable name: "Code.exe" -> "VS Code". */
export function appName(exe: string | null): string | null {
  if (!exe) return null;
  const base = exe.replace(/\.exe$/i, '');
  return KNOWN_APPS[base.toLowerCase()] ?? base;
}

const BADGE_COLORS = ['#FFB38A', '#8AB8FF', '#B9A6FF', '#FFD978', '#9FE3A8', '#E6A8D8', '#C3C5CD'];

/** Stable pastel colour for an app badge (DESIGN.md, "App badges"). */
export function badgeColor(name: string | null): string {
  const key = (name ?? '').toLowerCase();
  let hash = 0;
  for (let i = 0; i < key.length; i++) hash = (Math.imul(hash, 31) + key.charCodeAt(i)) | 0;
  return BADGE_COLORS[Math.abs(hash) % BADGE_COLORS.length] ?? '#C3C5CD';
}

export function badgeInitial(name: string | null): string {
  const first = name?.trim().charAt(0);
  return first ? first.toUpperCase() : '?';
}

/** Type label for the meta line. */
export function typeLabel(entry: {
  kind: 'text' | 'link';
  looksLikeCode: boolean;
  lineCount: number;
}): string {
  if (entry.kind === 'link') return 'Link';
  const base = entry.looksLikeCode ? 'Code' : 'Text';
  return entry.lineCount > 1 ? `${base}, ${entry.lineCount} Zeilen` : base;
}

/** Countdown text "m:ss" for the remaining time of a secret. */
export function countdown(expiresAtMs: number, nowMs: number): string {
  const total = Math.max(0, Math.ceil((expiresAtMs - nowMs) / 1000));
  const m = Math.floor(total / 60);
  const s = total % 60;
  return `${m}:${String(s).padStart(2, '0')}`;
}

/** Remaining share of a secret's time, 1 = full, 0 = expired. */
export function remainingFraction(
  detectedAtMs: number,
  expiresAtMs: number,
  nowMs: number,
): number {
  const total = expiresAtMs - detectedAtMs;
  if (total <= 0) return 0;
  return Math.max(0, Math.min(1, (expiresAtMs - nowMs) / total));
}

/** Meta line of a secret row (DESIGN.md 6.2). */
export function secretMeta(
  secret: { label: string; expiresAtMs: number | null; kept: boolean; wiped: boolean },
  nowMs: number,
): string {
  if (secret.wiped) return 'verweht · gelöscht';
  if (secret.kept) return `${secret.label} · behalten`;
  if (secret.expiresAtMs === null) return `${secret.label} · wird nie gespeichert`;
  return `${secret.label} · löscht in ${countdown(secret.expiresAtMs, nowMs)}`;
}
