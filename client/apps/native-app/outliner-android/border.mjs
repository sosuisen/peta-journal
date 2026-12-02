// Copies into generated/ what two modules publish for the Android shell (ADR 101): the Kotlin of
// the border from the dist/ of client-native-bridge, and the class that calls the core with the
// core as a library for each kind of device from the dist/ of client-shell-embedded. It builds
// nothing: the publish stages of their jobs in scripts/checks.mjs make those dist/ folders.
//
//   node border.mjs

import { cpSync, existsSync, rmSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = resolve(fileURLToPath(import.meta.url), '..');

export const DIST = {
  border: join(HERE, '../../../libs/client-native-bridge/dist/android'),
  core: join(HERE, '../../../libs/client-shell-embedded/dist/android'),
};

// What each dist/ must hold, and the job that publishes it
const PARTS = [
  ['border', 'kotlin', 'client-native-bridge-android'],
  ['core', 'kotlin', 'client-shell-embedded-android'],
  ['core', 'jniLibs', 'client-shell-embedded-android'],
];

// Replaces `generated` with the folders of `dist`. Throws, with how to make them, when one is
// missing
export function copyBorder(dist, generated) {
  for (const [from, part, job] of PARTS) {
    if (!existsSync(join(dist[from], part))) {
      throw new Error(
        `${join(dist[from], part)} がない。${job}が公開するもので、Linuxでリポジトリの直下で次のコマンドで作れる（client-shell-embedded-androidにはANDROID_NDK_HOMEが要る）:\n  node scripts/checks.mjs run ${job}`,
      );
    }
  }
  rmSync(generated, { recursive: true, force: true });
  for (const [from, part] of PARTS) {
    cpSync(join(dist[from], part), join(generated, part), { recursive: true });
  }
  // The generator of the border writes a build script for a project of its own. Here the types
  // are sources of the app, and Gradle would compile the script as one of them
  rmSync(join(generated, 'kotlin', 'build.gradle.kts'), { force: true });
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    copyBorder(DIST, join(HERE, 'generated'));
  } catch (e) {
    console.error(e.message);
    process.exit(1);
  }
}
