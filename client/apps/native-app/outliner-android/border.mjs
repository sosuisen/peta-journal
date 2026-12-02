// Copies the Kotlin of the border and the core as a library for each kind of device from the
// dist/ of the Android bridge, what the job client-native-bridge-android publishes, into
// generated/ (ADR 101). It builds nothing: the publish stage of client-native-bridge-android in
// scripts/checks.mjs makes that dist/.
//
//   node border.mjs

import { cpSync, existsSync, rmSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = resolve(fileURLToPath(import.meta.url), '..');

export const DIST = join(HERE, '../../../libs/client-native-bridge/dist/android');

// Replaces `generated` with the folders of `dist`. Throws, with how to make them, when one is
// missing
export function copyBorder(dist, generated) {
  for (const part of ['kotlin', 'jniLibs']) {
    if (!existsSync(join(dist, part))) {
      throw new Error(
        `${join(dist, part)} がない。client-native-bridge-androidが公開するもので、Linuxでリポジトリの直下で次のコマンドで作れる（ANDROID_NDK_HOMEが要る）:\n  node scripts/checks.mjs run client-native-bridge-android`,
      );
    }
  }
  rmSync(generated, { recursive: true, force: true });
  for (const part of ['kotlin', 'jniLibs']) {
    cpSync(join(dist, part), join(generated, part), { recursive: true });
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
