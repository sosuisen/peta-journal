// The coverage of atlas.js in the e2e tests (#1310). Each test in Chromium keeps what V8
// counted of atlas.js (tests/atlas-coverage.ts). This adds those up after `npm run e2e`, writes
// the report into coverage/atlas, and fails under the floor. Below the floor, the lines that no
// test runs are in coverage/atlas/index.html.
//
// Run with `node atlas-coverage.mjs`, after `npm run e2e` in this folder.

import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import MCR from 'monocart-coverage-reports';

// The floor of the lines covered, as for every other module (the verification skill)
const FLOOR = 90;

const here = fileURLToPath(new URL('.', import.meta.url));
const raw = join(here, 'coverage', 'atlas-raw');

const files = existsSync(raw)
  ? readdirSync(raw).filter(name => name.endsWith('.json'))
  : [];
if (files.length === 0) {
  console.error(
    `atlas.js: nothing was counted in ${raw}. Run \`npm run e2e\` first.`,
  );
  process.exit(1);
}

const mcr = MCR({
  name: 'atlas.js in the e2e tests',
  outputDir: join(here, 'coverage', 'atlas'),
  reports: ['v8', 'console-summary'],
  cleanCache: true,
});
for (const name of files) {
  await mcr.add(JSON.parse(readFileSync(join(raw, name), 'utf8')));
}
const results = await mcr.generate();
const lines = results?.summary.lines.pct;
if (typeof lines !== 'number' || lines < FLOOR) {
  console.error(
    `atlas.js: ${lines}% of the lines are covered, under ${FLOOR}%`,
  );
  process.exit(1);
}
console.log(`atlas.js: ${lines}% of the lines are covered`);
