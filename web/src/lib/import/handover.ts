/*
 * What the bookmark collected comes back in the part of the address after "#", which a browser
 * never sends to a server. It waits in the tab, because a sign-in may come in between.
 */
const KEY = 'acheron:collected';
const MAX_BYTES = 32 * 1024 * 1024;

export function keepCollected(): void {
  const packed = /^#collected=([\w-]+)$/.exec(location.hash)?.[1];
  if (!packed) return;
  try {
    sessionStorage.setItem(KEY, packed);
  } catch {
    // Without storage in the tab the file is still there.
  }
}

export function takeCollected(): string | null {
  const packed = sessionStorage.getItem(KEY);
  sessionStorage.removeItem(KEY);
  return packed;
}

export async function unpack(packed: string): Promise<string> {
  const bytes = Uint8Array.from(atob(packed.replace(/-/g, '+').replace(/_/g, '/')), (c) => c.charCodeAt(0));
  const reader = new Blob([bytes]).stream().pipeThrough(new DecompressionStream('gzip')).getReader();
  const parts: Uint8Array<ArrayBuffer>[] = [];
  let size = 0;
  for (let got = await reader.read(); !got.done; got = await reader.read()) {
    parts.push(got.value as Uint8Array<ArrayBuffer>);
    if ((size += got.value.length) > MAX_BYTES) throw new Error('This list is too long.');
  }
  return new Blob(parts).text();
}
