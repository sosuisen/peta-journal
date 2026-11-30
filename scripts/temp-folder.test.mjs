// Tests of the temporary folders of the tests of scripts/ (temp-folder.mjs). Each test runs a
// small test file of its own in another process, whose temporary folder is a folder of this test:
// other runs on the machine make folders with the same names, and they are not counted here.

import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { mkdirSync, readdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';
import { pathToFileURL } from 'node:url';
import { ROOT } from './checks.mjs';
import { tempFolder } from './temp-folder.mjs';

const HELPER = JSON.stringify(pathToFileURL(join(ROOT, 'scripts', 'temp-folder.mjs')).href);

// Runs `tests`, the body of a test file that has `tempFolder`, with `tmp` as the temporary folder
// of the OS. Returns the exit code and what is left in `tmp`
function run(tests) {
  const dir = tempFolder('peta-temp-folder-');
  const tmp = join(dir, 'tmp');
  mkdirSync(tmp);
  const file = join(dir, 'sample.test.mjs');
  writeFileSync(
    file,
    `import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { test } from 'node:test';
import { tempFolder } from ${HELPER};
${tests}
`,
  );
  // Without NODE_TEST_CONTEXT: with it, the file would answer as a child of this test run
  const { NODE_TEST_CONTEXT: _, ...env } = process.env;
  const r = spawnSync(process.execPath, [file], {
    encoding: 'utf8',
    env: { ...env, TMPDIR: tmp, TEMP: tmp, TMP: tmp },
  });
  return { status: r.status, output: r.stdout + r.stderr, left: readdirSync(tmp) };
}

// テストが作った一時フォルダーは、中にファイルがあっても、そのファイルのテストが終わると消える。
test('the folders that the tests of a file made are gone when its tests end, with the files in them', () => {
  const { status, output, left } = run(`
test('one', () => {
  writeFileSync(join(tempFolder('sample-one-'), 'a.txt'), 'a');
});
test('two', () => {
  tempFolder('sample-two-');
  tempFolder('sample-two-');
});
`);
  assert.equal(status, 0, output);
  assert.match(output, /pass 2/);
  assert.deepEqual(left, []);
});

// テストが落ちても、作った一時フォルダーは消える。
test('the folders are gone when a test fails, too', () => {
  const { status, output, left } = run(`
test('fails', () => {
  writeFileSync(join(tempFolder('sample-fails-'), 'a.txt'), 'a');
  throw new Error('a failure of the sample');
});
`);
  assert.equal(status, 1, output);
  assert.deepEqual(left, []);
});

// 一時フォルダーは、OSの一時フォルダーの下に、渡した名前の頭で作られ、呼ぶたびに別のものになる。
test('a folder is made under the temporary folder of the os, with the given start of its name, and is new each time', () => {
  const { status, output } = run(`
import assert from 'node:assert/strict';
import { existsSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { basename, dirname } from 'node:path';
test('names', () => {
  const one = tempFolder('sample-name-');
  const two = tempFolder('sample-name-');
  assert.notEqual(one, two);
  for (const dir of [one, two]) {
    assert.ok(existsSync(dir));
    assert.equal(dirname(dir), tmpdir());
    assert.match(basename(dir), /^sample-name-/);
  }
});
`);
  assert.equal(status, 0, output);
});
