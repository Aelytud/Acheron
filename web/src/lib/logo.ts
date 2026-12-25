/*
 * Logos of titles are drawn for posters: dark blue on transparent, white on nothing, black boxes.
 * Before one is shown its pixels are compared with the page it will stand on.
 */

export interface Pixels {
  /** RGBA, row by row. */
  data: ArrayLike<number>;
  width: number;
  height: number;
}

export interface Box {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** `keep` as it is, `tint` in the colour of the text, `text` instead of the logo. */
export type LogoUse = 'keep' | 'tint' | 'text';

const VISIBLE = 48;
const MIN_CONTRAST = 2.6;
/** Share of the logo that must stand out from the page. */
const READABLE = 0.4;
/** The same for each strip across the logo: one word in the colour of the page is enough to spoil it. */
const READABLE_STRIP = 0.22;
const STRIPS = 10;
/** Strips with less of the logo are ornaments. */
const STRIP_SHARE = 0.05;
/** A logo that is drawn in several tones inside its shape becomes a blot in one colour. */
const MAX_DETAIL = 0.035;
/** The same for one that glows: the light would become a cloud. */
const MAX_GLOW = 0.4;
/** A logo that fills more of its box is a picture or a sign, and only a block when tinted. */
const BLOCK = 0.72;
const SOLID = 0.94;

const linear = (v: number): number => (v <= 10 ? v / 3295 : ((v / 255 + 0.055) / 1.055) ** 2.4);
export const luminance = (r: number, g: number, b: number): number => 0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b);
const contrast = (a: number, b: number): number => (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);

/** What to do with a logo on a page of this luminance, and the part of it that is not empty. */
export function judgeLogo({ data, width, height }: Pixels, page: number): { use: LogoUse; box: Box } {
  let [left, top, right, bottom] = [width, height, -1, -1];
  let seen = 0;
  let readable = 0;
  let detail = 0;
  let glow = 0;
  const rows = Array.from({ length: height }, () => ({ seen: 0, readable: 0 }));
  for (let y = 0; y < height; y += 1) {
    for (let x = 0; x < width; x += 1) {
      const i = (y * width + x) * 4;
      if (data[i + 3]! < VISIBLE) continue;
      const light = luminance(data[i]!, data[i + 1]!, data[i + 2]!);
      const stands = contrast(light, page) >= MIN_CONTRAST;
      // Two pixels on, both well inside the shape: its smooth edge does not count.
      const j = i + 8;
      if (x + 2 < width && data[i + 3]! > 230 && data[j + 3]! > 230 && contrast(light, luminance(data[j]!, data[j + 1]!, data[j + 2]!)) > 1.7) detail += 1;
      seen += 1;
      if (data[i + 3]! < 200) glow += 1;
      rows[y]!.seen += 1;
      if (stands) {
        readable += 1;
        rows[y]!.readable += 1;
      }
      left = Math.min(left, x);
      right = Math.max(right, x);
      top = Math.min(top, y);
      bottom = Math.max(bottom, y);
    }
  }
  const box = { x: left, y: top, width: right - left + 1, height: bottom - top + 1 };
  if (seen === 0) return { use: 'text', box: { x: 0, y: 0, width, height } };
  const filled = seen / (box.width * box.height);
  if (filled > SOLID) return { use: 'text', box };
  const isLost = Array.from({ length: STRIPS }, (_, n) => rows.slice(top + Math.floor((n * box.height) / STRIPS), top + Math.ceil(((n + 1) * box.height) / STRIPS)))
    .map((strip) => ({ seen: strip.reduce((sum, r) => sum + r.seen, 0), readable: strip.reduce((sum, r) => sum + r.readable, 0) }))
    .some((strip) => strip.seen / seen > STRIP_SHARE && strip.readable / strip.seen < READABLE_STRIP);
  const stands = readable / seen >= READABLE;
  if (stands && !isLost) return { use: 'keep', box };
  if (filled <= BLOCK && detail / seen <= MAX_DETAIL && glow / seen <= MAX_GLOW) return { use: 'tint', box };
  return { use: stands ? 'keep' : 'text', box };
}

/** Same weight for a long word and a square sign: equal area inside the limits. */
export function logoSize(box: { width: number; height: number }, max: [width: number, height: number]): { width: number; height: number } {
  const ratio = box.width / box.height;
  const area = max[0] * max[1] * 0.62;
  const height = Math.min(Math.sqrt(area / ratio), max[1], max[0] / ratio);
  return { width: Math.round(height * ratio), height: Math.round(height) };
}

/* ---------- in the browser ---------- */

export interface Logo {
  src: string;
  width: number;
  height: number;
}

const WAIT_MS = 1500;
const MEASURED_WIDTH = 240;
const pictures = new Map<string, Promise<HTMLImageElement | null>>();

/** Without the consent of the host the pixels cannot be read; then the name is written instead. */
function picture(url: string): Promise<HTMLImageElement | null> {
  let found = pictures.get(url);
  if (!found) {
    found = new Promise((done) => {
      const img = new Image();
      img.crossOrigin = 'anonymous';
      img.referrerPolicy = 'no-referrer';
      img.onload = () => done(img.naturalWidth > 0 ? img : null);
      img.onerror = () => done(null);
      img.src = url;
    });
    pictures.set(url, found);
  }
  return found;
}

function canvas(width: number, height: number): CanvasRenderingContext2D | null {
  const node = document.createElement('canvas');
  node.width = Math.max(1, Math.round(width));
  node.height = Math.max(1, Math.round(height));
  return node.getContext('2d', { willReadFrequently: true });
}

/** `#fff` or `rgb(...)` as the browser sees it. */
function rgb(colour: string): [number, number, number] {
  const ctx = canvas(1, 1);
  if (!ctx) return [0, 0, 0];
  ctx.fillStyle = colour;
  ctx.fillRect(0, 0, 1, 1);
  const [r = 0, g = 0, b = 0] = ctx.getImageData(0, 0, 1, 1).data;
  return [r, g, b];
}

function draw(img: HTMLImageElement, page: string, ink: string, max: [number, number]): Logo | null {
  const scale = Math.min(1, MEASURED_WIDTH / img.naturalWidth);
  const small = canvas(img.naturalWidth * scale, img.naturalHeight * scale);
  if (!small) return null;
  const { width, height } = small.canvas;
  small.drawImage(img, 0, 0, width, height);
  const { use, box } = judgeLogo({ data: small.getImageData(0, 0, width, height).data, width, height }, luminance(...rgb(page)));
  if (use === 'text') return null;
  const size = logoSize(box, max);
  const sharp = canvas(size.width * 2, size.height * 2);
  if (!sharp) return null;
  const from = [box.x / scale, box.y / scale, box.width / scale, box.height / scale] as const;
  sharp.imageSmoothingQuality = 'high';
  sharp.drawImage(img, ...from, 0, 0, sharp.canvas.width, sharp.canvas.height);
  if (use === 'tint') {
    sharp.globalCompositeOperation = 'source-in';
    sharp.fillStyle = ink;
    sharp.fillRect(0, 0, sharp.canvas.width, sharp.canvas.height);
  }
  return { src: sharp.canvas.toDataURL('image/png'), ...size };
}

/** The logo as it can be read on this page, or `null` for the written name. */
export async function readableLogo(url: string, page: string, ink: string, max: [width: number, height: number]): Promise<Logo | null> {
  const late = new Promise<null>((done) => setTimeout(() => done(null), WAIT_MS));
  const img = await Promise.race([picture(url), late]);
  if (!img) return null;
  try {
    return draw(img, page, ink, max);
  } catch {
    return null;
  }
}
