import adapter from '@sveltejs/adapter-static';
import { kronosCsp } from '@aelytud/kronos-ui/csp';
import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';

/** @type {import('@sveltejs/kit').Config} */
const config = {
  preprocess: vitePreprocess(),
  kit: {
    // An open tab notices a release within a minute, see the root layout.
    version: { pollInterval: 60_000 },
    adapter: adapter({ fallback: 'index.html' }),
    // Hashes SvelteKit's inline bootstrap into a <meta> CSP; nginx adds frame-ancestors etc.
    csp: kronosCsp({
      // Posters, backgrounds and episode pictures come from the metadata addons (any host).
      'img-src': ['https:'],
      // hls.js feeds the video through a MediaSource (blob:) and parses segments in a worker.
      'media-src': ['self', 'blob:'],
      // Trailers, loaded when somebody opens one.
      'frame-src': ['https://www.youtube-nocookie.com'],
      // The import reads these accounts straight from the browser.
      'connect-src': ['https://link.stremio.com', 'https://api.strem.io', 'https://api.nuvio.tv'],
      'worker-src': ['self', 'blob:']
    })
  }
};

export default config;
