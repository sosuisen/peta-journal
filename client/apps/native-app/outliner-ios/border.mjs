// Copies into generated/ what two modules publish for the iOS shell (ADR 101): the core with the
// journal inside, as a library for a device, the simulator and the Mac, with the Swift that calls
// it (PetaCore), from the dist/ of client-shell-embedded. The Swift types of the border
// (PetaTypes) stay in the dist/ of client-native-bridge, where Package.swift reads them: SwiftPM
// takes a package of one name from one place only, and swift-shared reads them there too. It only
// checks that they are there. It builds nothing: the publish stages of their jobs in
// scripts/checks.mjs make those dist/ folders.
//
//   node border.mjs           copies the core into generated/
//   node border.mjs --check   copies nothing: stops with how to make a part that is missing

import { cpSync, existsSync, rmSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = resolve(fileURLToPath(import.meta.url), '..');

export const DIST = {
  types: join(HERE, '../../../libs/client-native-bridge/dist/apple'),
  core: join(HERE, '../../../libs/client-shell-embedded/dist/apple'),
};

// What each dist/ must hold, and the job that publishes it
const PARTS = [
  ['types', 'swift/PetaTypes', 'client-native-bridge-apple'],
  ['core', 'PetaCore', 'client-shell-embedded-apple'],
];

// Throws, with how to make it, when a part of `dist` is missing
export function checkBorder(dist) {
  for (const [from, part, job] of PARTS) {
    if (!existsSync(join(dist[from], part))) {
      throw new Error(
        `${join(dist[from], part)} がない。${job}が公開するもので、macOSでリポジトリの直下で次のコマンドで作れる:\n  node scripts/checks.mjs run ${job}`,
      );
    }
  }
}

// Replaces `generated` with the core of `dist`. Throws, with how to make them, when a part is
// missing
export function copyBorder(dist, generated) {
  checkBorder(dist);
  rmSync(generated, { recursive: true, force: true });
  cpSync(join(dist.core, 'PetaCore'), join(generated, 'PetaCore'), { recursive: true });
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
