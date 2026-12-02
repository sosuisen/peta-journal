import { existsSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { defineConfig, searchForWorkspaceRoot } from 'vite';
import react from '@vitejs/plugin-react';

/**
 * The journal server serves the built app (ADR 010). `npm run dev` serves it from Vite with
 * hot reload, and sends the API to the server at PETA_API, the developer's own by default.
 */
const api = process.env.PETA_API ?? 'http://localhost:8087';

/** The folder of this app. */
const here = dirname(fileURLToPath(import.meta.url));

/**
 * The root of the repository, found by the fonts of the clients in it. It is searched for and
 * not written as a relative path: Stryker runs the tests in a copy of this app two folders
 * deeper.
 */
function repositoryRoot(): string {
  let dir = here;
  while (!existsSync(join(dir, 'client', 'assets'))) {
    const up = dirname(dir);
    if (up === dir) {
      throw new Error('no client/assets above this app');
    }
    dir = up;
  }
  return dir;
}

const root = repositoryRoot();
/** The fonts of the clients. */
const clientAssets = join(root, 'client', 'assets');
/** The examples of the core that every shell runs in its tests (ADR 089). */
const commonTests = join(root, 'client', 'tools', 'shell-check', 'common');

export default defineConfig({
  plugins: [react()],
  resolve: {
    alias: {
      // The scripts of the canvas of the atlas, copied by `npm run border` from what atlas/web
      // publishes in its dist/ (ADR 101, #1504)
      '@atlas-web': join(here, 'src', 'atlas'),
      '@client-assets': clientAssets,
      '@common-tests': commonTests,
    },
  },
  build: {
    // At the root: `/assets/` of the server is the images pasted into the journal
    assetsDir: '',
  },
  server: {
    port: 5181,
    proxy: { '/api': { target: api, changeOrigin: true } },
    fs: {
      // The app, the fonts, and the examples of the core
      allow: [searchForWorkspaceRoot(process.cwd()), clientAssets, commonTests],
    },
  },
});
