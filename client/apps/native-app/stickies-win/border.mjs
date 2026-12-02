// Copies into generated/ what two modules publish for the Windows shell (ADR 101): the C# types
// of the border (csharp/PetaTypes.csproj), from the dist/ of client-native-bridge, and the core as
// a library with the C# that calls it (PetaCore), from the dist/ of client-shell-http. The NuGet
// package beside the core is not used. It builds nothing: the publish stages of their jobs in
// scripts/checks.mjs make those dist/ folders.
//
//   node border.mjs           copies them into generated/
//   node border.mjs --check   copies nothing: stops with how to make a part that is missing

import { cpSync, existsSync, rmSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = resolve(fileURLToPath(import.meta.url), '..');

export const DIST = {
  types: join(HERE, '../../../libs/client-native-bridge/dist/csharp'),
  core: join(HERE, '../../../libs/client-shell-http/dist/csharp'),
};

// What each dist/ must hold, and the job that publishes it
const PARTS = [
  ['types', 'csharp', 'client-native-bridge-csharp'],
  ['core', 'PetaCore', 'client-shell-http-csharp'],
];

// Throws, with how to make it, when a part of `dist` is missing
export function checkBorder(dist) {
  for (const [from, part, job] of PARTS) {
    if (!existsSync(join(dist[from], part))) {
      throw new Error(
        `${join(dist[from], part)} がない。${job}が公開するもので、Windowsでリポジトリの直下で次のコマンドで作れる:\n  node scripts/checks.mjs run ${job}`,
      );
    }
  }
}

// Replaces `generated` with the parts of `dist`. Throws, with how to make them, when a part is
// missing
export function copyBorder(dist, generated) {
  checkBorder(dist);
  rmSync(generated, { recursive: true, force: true });
  for (const [from, part] of PARTS) cpSync(join(dist[from], part), join(generated, part), { recursive: true });
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    if (process.argv[2] === '--check') checkBorder(DIST);
    else copyBorder(DIST, join(HERE, 'generated'));
  } catch (e) {
    console.error(e.message);
    process.exit(1);
  }
}
