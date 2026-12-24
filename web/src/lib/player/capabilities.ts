import type { ClientCapabilities } from '$lib/types/playback.js';

const VIDEO: Record<string, string> = {
  h264: 'video/mp4; codecs="avc1.640028"',
  hevc: 'video/mp4; codecs="hvc1.2.4.L153.B0"',
  av1: 'video/mp4; codecs="av01.0.08M.10"',
  vp9: 'video/mp4; codecs="vp09.00.40.08"'
};

const AUDIO: Record<string, string> = {
  aac: 'audio/mp4; codecs="mp4a.40.2"',
  ac3: 'audio/mp4; codecs="ac-3"',
  eac3: 'audio/mp4; codecs="ec-3"',
  opus: 'audio/mp4; codecs="opus"',
  flac: 'audio/mp4; codecs="flac"',
  mp3: 'audio/mpeg'
};

function decodes(type: string): boolean {
  const sources = window as { MediaSource?: typeof MediaSource; ManagedMediaSource?: typeof MediaSource };
  const source = sources.MediaSource ?? sources.ManagedMediaSource;
  if (source?.isTypeSupported(type)) return true;
  // Without a MediaSource (older iPhones) the media element plays HLS itself.
  return !source && document.createElement('video').canPlayType(type) !== '';
}

/**
 * HDR counts as supported on an HDR screen, or when the browser knows the PQ curve and maps it to
 * the screen itself. The nonsense value checks that the browser reads the parameter at all.
 */
function decodesHdr(codecs: string[]): boolean {
  const tenBit = codecs.filter((c) => c === 'hevc' || c === 'av1').map((c) => VIDEO[c]!);
  if (tenBit.length === 0) return false;
  if (matchMedia('(dynamic-range: high)').matches || matchMedia('(video-dynamic-range: high)').matches) return true;
  return tenBit.some((type) => decodes(`${type}; eotf="smpte2084"`) && !decodes(`${type}; eotf="none-such"`));
}

/** What this browser plays without conversion. `broken` are codecs that failed in this visit. */
export function clientCapabilities(broken: ReadonlySet<string> = new Set()): ClientCapabilities {
  const videoCodecs = Object.keys(VIDEO).filter((c) => !broken.has(c) && decodes(VIDEO[c]!));
  return {
    videoCodecs,
    audioCodecs: Object.keys(AUDIO).filter((c) => decodes(AUDIO[c]!)),
    hdr: decodesHdr(videoCodecs),
    maxHeight: null
  };
}
