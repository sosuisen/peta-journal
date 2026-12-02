// Copies the wasm of the core and the TypeScript types of the border from the dist/ of
// client-web-bridge, what that module publishes, into src/wasm and src/border, and the
// declarations of the canvas of the atlas from the dist/ of atlas/web into src/atlas (ADR 101).
// It builds nothing: the publish stages of client-web-bridge and atlas-web in scripts/checks.mjs
// make those dist/.
//
//   node border.mjs

import { cpSync, existsSync, rmSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = resolve(fileURLToPath(import.meta.url), '..');

export const DIST = join(HERE, '../../../libs/client-web-bridge/dist');
export const ATLAS_DIST = join(HERE, '../../../../atlas/web/dist');

// Replaces src/wasm and src/border under `src` with the folders of `dist`. Throws, with how to
// make them, when one is missing
export function copyBorder(dist, src) {
  for (const part of ['wasm', 'border']) {
    if (!existsSync(join(dist, part))) {
      throw new Error(
        `${join(dist, part)} がない。client-web-bridgeが公開するもので、リポジトリの直下で次のコマンドで作れる:\n  node scripts/checks.mjs run client-web-bridge`,
      );
    }
  }
  for (const part of ['wasm', 'border']) {
    rmSync(join(src, part), { recursive: true, force: true });
    cpSync(join(dist, part), join(src, part), { recursive: true });
  }
}

// Replaces src/atlas under `src` with the declarations of the canvas of the atlas in `dist`.
// Throws, with how to make them, when they are missing
export function copyAtlasApi(dist, src) {
  const api = join(dist, 'atlas-api.d.ts');
  if (!existsSync(api)) {
    throw new Error(
      `${api} がない。atlas/webが公開するもので、リポジトリの直下で次のコマンドで作れる:\n  node scripts/checks.mjs run atlas-web`,
    );
  }
  rmSync(join(src, 'atlas'), { recursive: true, force: true });
  cpSync(api, join(src, 'atlas', 'atlas-api.d.ts'));
}

if (
  process.argv[1] &&
  resolve(process.argv[1]) === fileURLToPath(import.meta.url)
) {
  try {
    copyBorder(DIST, join(HERE, 'src'));
    copyAtlasApi(ATLAS_DIST, join(HERE, 'src'));
  } catch (e) {
    console.error(e.message);
    process.exit(1);
  }
}
