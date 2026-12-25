import type { ImageSlot } from './types/library.js';

export const PICTURE_SIZE: Record<ImageSlot, [width: number, height: number]> = {
  poster: [800, 1200],
  background: [1920, 1080]
};

/** The middle part of a picture that has the shape of the target. */
export function cover(width: number, height: number, [w, h]: [number, number]): { x: number; y: number; width: number; height: number } {
  const scale = Math.min(width / w, height / h);
  const part = { width: w * scale, height: h * scale };
  return { x: (width - part.width) / 2, y: (height - part.height) / 2, ...part };
}

/** Cut to the shape of the slot and made small enough to send, whatever the camera delivered. */
export async function fitPicture(file: Blob, slot: ImageSlot): Promise<Blob> {
  const picture = await createImageBitmap(file).catch(() => {
    throw new Error('This file is not a picture the browser can read.');
  });
  const part = cover(picture.width, picture.height, PICTURE_SIZE[slot]);
  const scale = Math.min(1, PICTURE_SIZE[slot][0] / part.width);
  const canvas = document.createElement('canvas');
  canvas.width = Math.round(part.width * scale);
  canvas.height = Math.round(part.height * scale);
  canvas.getContext('2d')?.drawImage(picture, part.x, part.y, part.width, part.height, 0, 0, canvas.width, canvas.height);
  picture.close();
  return new Promise((done, failed) => {
    canvas.toBlob((blob) => (blob ? done(blob) : failed(new Error('The picture could not be converted.'))), 'image/jpeg', 0.86);
  });
}

/** Own pictures carry the place to look at in their address: `focus=60-20`, percent from left and top. */
export function focusOf(src: string | null): string | null {
  const found = src?.match(/[?&]focus=(\d{1,3})-(\d{1,3})(?:&|$)/);
  return found ? `${Math.min(100, Number(found[1]))}% ${Math.min(100, Number(found[2]))}%` : null;
}

/** Metahub has the same background in 1920 pixels for wide screens. */
export function widePicture(src: string): string {
  return src.replace(/^(https:\/\/images\.metahub\.space\/background\/)medium\//, '$1large/');
}
