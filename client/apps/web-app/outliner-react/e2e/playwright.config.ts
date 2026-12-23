import { defineConfig } from '@playwright/test';
import {
  copyFileSync,
  mkdirSync,
  mkdtempSync,
  rmSync,
  writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

/**
 * End-to-end tests drive the real app the way it runs for the user (ADR 010): one journal
 * server, on its own port with a fresh, throw-away data directory, that answers the API and
 * serves the frontend that `npm run build` of the React shell built (ADR 079).
 *
 * The run builds the server and the frontend first.
 */
export const serverPort = 8187;
export const dataDir = mkdtempSync(join(tmpdir(), 'peta-journal-e2e-'));
/**
 * Removes `dataDir` when the process ends. Playwright reads this file in its own process and
 * again in each worker, so each of them makes a folder, and each removes its own here. The
 * folders stayed after every run, about 5MB for the one of the server, and filled the temporary
 * folder of the machine (#1407).
 *
 * Why not a global teardown: it runs before Playwright stops the server, which still writes
 * into the folder then, and it does not run in the workers.
 *
 * A folder that cannot be removed fails no run: the tests are over, and their result stands.
 * The reason is printed. On Windows a file stays open for a moment after its process is stopped,
 * so the removal tries again for about a second.
 */
process.on('exit', () => {
  try {
    rmSync(dataDir, {
      recursive: true,
      force: true,
      maxRetries: 10,
      retryDelay: 100,
    });
  } catch (error) {
    console.warn(`the temporary folder ${dataDir} stays: ${String(error)}`);
  }
});
/** The markdown folder the test server exports to. Lives inside `dataDir`, never the user's. */
export const markdownDir = join(dataDir, 'markdown');
/** The React shell under test, where its package.json is. */
const shellDir = resolve(__dirname, '..');
/** Not `dist`: that folder belongs to the developer's own server, which may be reading it now. */
const frontendDir = resolve(shellDir, 'dist-e2e');

/**
 * Writes the test server's own config.json. It names no markdown folder: a throw-away server
 * has `markdown/` under its folder. Its `docs/` is there from the start, as in a folder in use:
 * the server watches the folder from its start then, and a file a test writes is taken in at
 * once, not after the next look for the folders.
 */
function writeConfig(): void {
  const configDir = join(dataDir, 'config');
  mkdirSync(configDir, { recursive: true });
  mkdirSync(join(markdownDir, 'docs'), { recursive: true });
  writeFileSync(
    join(configDir, 'config.json'),
    JSON.stringify({ weekNumbering: 'iso' }),
  );
  writeAutoTemplate(
    join(markdownDir, 'settings', 'functions', 'auto-template'),
  );
}

/** The pages and the tag the templates of the test server answer. */
export const templatePagePrefix = 'template-new-';
export const templateTag = 'template-tag';

/**
 * Puts the real auto-template extension into the test server, with templates of its own.
 * Not the sample template.md: its weekday templates would fill the journal pages of other tests.
 */
function writeAutoTemplate(dir: string): void {
  const source = resolve(
    __dirname,
    '../../../../../ext-functions/auto-template',
  );
  mkdirSync(dir, { recursive: true });
  for (const file of ['config.json', 'main.js'])
    copyFileSync(join(source, file), join(dir, file));
  writeFileSync(
    join(dir, 'e2e.md'),
    [
      '---',
      `pattern: /^${templatePagePrefix}/`,
      '---',
      'from page template',
      '',
      '---',
      `tag: ${templateTag}`,
      '---',
      'from tag template',
      '',
    ].join('\n'),
  );
}

/**
 * Builds the frontend into `frontendDir`. Runs in `shellDir`. The wasm of the core is always a
 * release build, so the timing test (`PETA_TIMING=1`) needs nothing more.
 */
function frontendBuildCommand(): string {
  return `npm run build -- --outDir ${JSON.stringify(frontendDir)} --emptyOutDir`;
}

const serverDir = resolve(__dirname, '../../../../../journal');

/**
 * Builds the server. Without this the tests ran against whatever binary was there: on
 * 2026-11-11 a binary a few commits old made a test of a new request fail, and it looked like
 * a bug of the app. A build with nothing to do takes under a second.
 */
function serverBuildCommand(): string {
  return `cargo build --release --manifest-path ${JSON.stringify(join(serverDir, 'Cargo.toml'))}`;
}

function serverCommand(): string {
  writeConfig();
  const binary = join(
    serverDir,
    'target/release/journal-server' +
      (process.platform === 'win32' ? '.exe' : ''),
  );
  return [
    JSON.stringify(binary),
    '--port',
    String(serverPort),
    // Everything the server writes is under this folder. Started with `--data-dir` alone, a
    // test server read `~/.peta-journal/config.json` and exported the test pages into the
    // user's real markdown folder, which the user's own server then imported. That overwrote
    // real journal pages once (see ADR 002)
    '--throwaway-dir',
    JSON.stringify(dataDir),
    '--frontend-dir',
    JSON.stringify(frontendDir),
  ].join(' ');
}

export default defineConfig({
  testDir: 'tests',
  timeout: 30_000,
  fullyParallel: false,
  workers: 1,
  reporter: 'list',
  // Fails the whole run before any test writes a page unless the server is confined to `dataDir`.
  globalSetup: './tests/global-setup.ts',
  use: {
    baseURL: `http://localhost:${serverPort}`,
    trace: 'retain-on-failure',
  },
  webServer: {
    // The server starts only after both builds, so no test ever sees an older build
    command: `${serverBuildCommand()} && ${frontendBuildCommand()} && ${serverCommand()}`,
    cwd: shellDir,
    url: `http://localhost:${serverPort}/`,
    // Long enough for a first build of the server and the frontend
    timeout: 900_000,
    reuseExistingServer: false,
  },
});
