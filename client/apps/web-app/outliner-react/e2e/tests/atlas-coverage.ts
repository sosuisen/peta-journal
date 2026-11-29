import { Page, test as base } from '@playwright/test';
import { mkdirSync, writeFileSync } from 'node:fs';
import { randomUUID } from 'node:crypto';
import { join } from 'node:path';

/**
 * Where each test keeps what V8 counted of atlas.js while it ran. `atlas-coverage.mjs` adds
 * them up after the run, and fails under the floor (#1310). The setup of the run empties it.
 */
export const atlasRawDir = join(__dirname, '..', 'coverage', 'atlas-raw');

/** The name every copy of atlas.js is counted under: the app loads a copy that Vite made */
export const ATLAS_NAME = 'atlas/web/atlas.js';

type Entry = Awaited<ReturnType<Page['coverage']['stopJSCoverage']>>[number];

/**
 * An entry of atlas.js as the file is: under one name, without the line that names the source
 * of a script added by `addScriptTag`. The copies are then one file to the report. That line
 * comes last, so only the ranges that reach into it are cut.
 */
function asFile(entry: Entry): Entry {
  const source = (entry.source ?? '').replace(/\n\/\/# sourceURL=[^\n]*$/, '');
  const functions = entry.functions.map(f => ({
    ...f,
    ranges: f.ranges.map(r => ({
      ...r,
      startOffset: Math.min(r.startOffset, source.length),
      endOffset: Math.min(r.endOffset, source.length),
    })),
  }));
  return { ...entry, url: ATLAS_NAME, source, functions };
}

/**
 * The `test` of the tests that draw an atlas: it counts the lines of atlas.js that run, in
 * Chromium, whatever page loads it. atlas.js is known by its class, as the app loads it under
 * a name of the build and a test adds it to a page of its own.
 */
export const test = base.extend<{ atlasCoverage: void }>({
  atlasCoverage: [
    async ({ page, browserName }, use) => {
      if (browserName !== 'chromium') {
        await use();
        return;
      }
      await page.coverage.startJSCoverage({ resetOnNavigation: false });
      await use();
      const entries = await page.coverage.stopJSCoverage();
      const atlas = entries
        .filter(entry => entry.source?.includes('class AtlasCanvas'))
        .map(entry => asFile(entry));
      if (atlas.length > 0) {
        mkdirSync(atlasRawDir, { recursive: true });
        writeFileSync(
          join(atlasRawDir, `${randomUUID()}.json`),
          JSON.stringify(atlas),
        );
      }
    },
    { auto: true },
  ],
});
