const DASH = /\s*[-\u2013\u2014]\s*/;

/** `2011-2019` → `2011 to 2019`, `2022-` → `Since 2022`. */
export function yearText(year: string | null): string {
  if (!year) return '';
  const [from = '', to = ''] = year.split(DASH);
  if (!DASH.test(year) || from === to) return from.replace(/^since/, 'Since');
  return to ? `${from} to ${to}` : `Since ${from}`;
}

/** `3:07`, `1:02:45`. */
export function clock(secs: number): string {
  const s = Math.max(0, Math.floor(Number.isFinite(secs) ? secs : 0));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const pad = (n: number): string => String(n).padStart(2, '0');
  return h > 0 ? `${h}:${pad(m)}:${pad(s % 60)}` : `${m}:${pad(s % 60)}`;
}

/** `48 min`, `2 h 6 min`. */
export function minutes(secs: number): string {
  const total = Math.max(1, Math.round(secs / 60));
  const h = Math.floor(total / 60);
  const m = total % 60;
  if (h === 0) return `${m} min`;
  return m === 0 ? `${h} h` : `${h} h ${m} min`;
}

export function fileSize(bytes: number): string {
  const gib = bytes / 1024 ** 3;
  if (gib >= 1) return `${gib.toFixed(gib >= 10 ? 0 : 1)} GB`;
  return `${Math.max(1, Math.round(bytes / 1024 ** 2))} MB`;
}

export function episodeCode(season: number | null, episode: number | null): string {
  if (episode === null) return '';
  if (season === null) return `Episode ${episode}`;
  return season === 0 ? `Special ${episode}` : `S${season} E${episode}`;
}

/** `S1 E3, The kingsroad` */
export function episodeLine(season: number | null, episode: number | null, name: string | null): string {
  return [episodeCode(season, episode), name].filter(Boolean).join(', ');
}

export function dateText(iso: string): string {
  return new Date(iso).toLocaleDateString('en-GB', { day: 'numeric', month: 'long', year: 'numeric' });
}

/** `Today`, `Yesterday`, then the date. */
export function dayText(iso: string, now = new Date()): string {
  const start = (d: Date): number => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  const days = Math.round((start(now) - start(new Date(iso))) / 86_400_000);
  if (days === 0) return 'Today';
  if (days === 1) return 'Yesterday';
  return dateText(iso);
}

/** `ger`, `deu` and `de` all become `de`. */
export function languageCode(value: string | null): string | null {
  if (!value || !/^[a-z]{2,3}(-|$)/i.test(value)) return null;
  try {
    const code = new Intl.Locale(value).language;
    return code === 'und' ? null : code;
  } catch {
    return null;
  }
}

/** Name of a language code; words such as `German` or `Multi` stay as they are. */
export function languageName(value: string | null): string {
  if (!value) return 'Unknown language';
  const code = languageCode(value);
  if (!code) return value === 'und' ? 'Unknown language' : value;
  return new Intl.DisplayNames('en', { type: 'language', fallback: 'none' }).of(code) ?? value;
}
