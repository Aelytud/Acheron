export interface CueSpan {
  text: string;
  italic: boolean;
  bold: boolean;
}

export interface Cue {
  start: number;
  end: number;
  /** Shown in the upper part of the picture (the file asked for it, e.g. over burnt-in text). */
  top: boolean;
  lines: CueSpan[][];
}

const TIMING = /^((?:\d+:)?\d{2}:\d{2}[.,]\d{3})\s+-->\s+((?:\d+:)?\d{2}:\d{2}[.,]\d{3})(.*)$/;
const ENTITIES: Record<string, string> = { amp: '&', lt: '<', gt: '>', nbsp: '\u00a0', lrm: '', rlm: '' };

function seconds(stamp: string): number {
  return stamp
    .replace(',', '.')
    .split(':')
    .reduce((total, part) => total * 60 + Number(part), 0);
}

function decode(text: string): string {
  return text.replace(/&(\w+);/g, (whole, name: string) => ENTITIES[name] ?? whole);
}

/** Keeps italics and bold, drops every other tag (voices, classes, ASS overrides). */
function spans(raw: string): CueSpan[][] {
  let italic = 0;
  let bold = 0;
  return raw
    .replace(/\{\\[^}]*\}/g, '')
    .split('\n')
    .map((line) => {
      const out: CueSpan[] = [];
      for (const part of line.split(/(<[^>]*>)/)) {
        const tag = /^<(\/?)([a-z]*)/i.exec(part);
        if (tag) {
          const step = tag[1] ? -1 : 1;
          if (tag[2] === 'i') italic = Math.max(0, italic + step);
          if (tag[2] === 'b') bold = Math.max(0, bold + step);
        } else if (part) {
          out.push({ text: decode(part), italic: italic > 0, bold: bold > 0 });
        }
      }
      return out;
    })
    .filter((line) => line.some((s) => s.text.trim()));
}

/** Reads WebVTT; incomplete blocks at the end (the file is still being written) are skipped. */
export function parseVtt(source: string): Cue[] {
  const cues: Cue[] = [];
  for (const block of source.replace(/\r\n?/g, '\n').split(/\n{2,}/)) {
    const lines = block.split('\n');
    const at = lines.findIndex((l) => l.includes('-->'));
    const timing = at < 0 ? null : TIMING.exec(lines[at]!.trim());
    if (!timing) continue;
    const text = spans(lines.slice(at + 1).join('\n'));
    if (text.length === 0) continue;
    const line = /\bline:(-?\d+(?:\.\d+)?)(%?)/.exec(timing[3]!);
    const top = line !== null && Number(line[1]) >= 0 && Number(line[1]) < (line[2] ? 50 : 6);
    cues.push({ start: seconds(timing[1]!), end: seconds(timing[2]!), top, lines: text });
  }
  return cues.sort((a, b) => a.start - b.start);
}

export function cuesAt(cues: Cue[], time: number): Cue[] {
  return cues.filter((c) => c.start <= time && time < c.end);
}
