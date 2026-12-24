import { existsSync } from 'node:fs';
import { resolve } from 'node:path';
import { sveltekit } from '@sveltejs/kit/vite';
import tailwindcss from '@tailwindcss/vite';
import { defineConfig, loadEnv, type Alias, type PluginOption } from 'vite';

/*
 * Local development (port 5307):
 *   npm run dev       proxies /api to the backend (ACHERON_API_TARGET, default 127.0.0.1:8080)
 *                     as if from ACHERON_PUBLIC_URL (default: the same address with localhost)
 *   npm run dev:mock  serves a fake API (dev/mock-api.ts), no backend needed
 * Set KRONOS_UI_SRC (e.g. in web/.env.local) to a KronosUI checkout's packages/ui to work against
 * the kit's source with hot reload instead of the released tarball.
 */
function kitAliases(lib: string): Alias[] {
  return [
    { find: /^@aelytud\/kronos-ui$/, replacement: `${lib}/index.ts` },
    { find: /^@aelytud\/kronos-ui\/styles\.css$/, replacement: `${lib}/styles/index.css` },
    { find: /^@aelytud\/kronos-ui\/tailwind\.css$/, replacement: `${lib}/styles/tailwind.css` }
  ];
}

export default defineConfig(async ({ mode }) => {
  const env = { ...loadEnv(mode, process.cwd(), ''), ...process.env };
  const apiTarget = env.ACHERON_API_TARGET ?? 'http://127.0.0.1:8080';
  // The server only accepts writes from its own public URL, not from the dev server's.
  const origin = env.ACHERON_PUBLIC_URL ?? apiTarget.replace('127.0.0.1', 'localhost');
  const kitLib = env.KRONOS_UI_SRC ? resolve(env.KRONOS_UI_SRC, 'src/lib') : null;
  const kit = kitLib && existsSync(kitLib) ? kitLib : null;

  const mock = mode === 'mock';
  const plugins: PluginOption[] = [tailwindcss(), sveltekit()];
  if (mock) plugins.push((await import('./dev/mock-api')).mockApi());

  return {
    plugins,
    resolve: kit ? { alias: kitAliases(kit), dedupe: ['svelte'] } : undefined,
    server: {
      port: 5307,
      strictPort: true,
      fs: kit ? { allow: ['.', kit] } : undefined,
      proxy: mock ? undefined : { '/api': { target: apiTarget, changeOrigin: true, headers: { origin } } }
    }
  };
});
