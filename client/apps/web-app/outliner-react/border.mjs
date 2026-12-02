// Copies the wasm of the core and the TypeScript types of the border from the dist/ of
// client-web-bridge, what that module publishes, into src/wasm and src/border (ADR 101). It
// builds nothing: the publish stage of client-web-bridge in scripts/checks.mjs makes that dist/.
//
//   node border.mjs

import { cpSync, existsSync, rmSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = resolve(fileURLToPath(import.meta.url), '..');

export const DIST = join(HERE, '../../../libs/client-web-bridge/dist');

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

if (
  process.argv[1] &&
  resolve(process.argv[1]) === fileURLToPath(import.meta.url)
) {
  try {
    copyBorder(DIST, join(HERE, 'src'));
  } catch (e) {
    console.error(e.message);
    process.exit(1);
  }
}
