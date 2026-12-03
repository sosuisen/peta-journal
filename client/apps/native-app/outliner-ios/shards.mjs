// Splits the tests of outliner-ios into shards, reads what a shard ran, and checks that the shards
// together ran each test once (coverage.sh). The CI runs each shard in a job of its own, with
// PETA_IOS_SHARD and PETA_IOS_SHARDS (.github/workflows/ci.yml); here, one shard runs them all.
//
// A test is named "<bundle>/<class>/<method>", as -only-testing of xcodebuild names it. A bundle of
// unit tests stays whole in one shard: its tests take seconds, and each bundle that a shard runs
// starts in the simulator once more. The tests of the screen (a bundle whose name ends with
// UITests) are dealt one by one: one class of them takes most of the time of the run.
//
// Usage, in this folder:
//   node shards.mjs plan <enumeration.json> <shard> <shards> <dir>   writes the tests found and those
//                          of the shard into <dir>, and prints what -only-testing takes, one a line
//   node shards.mjs result <dir> <log>     writes <dir>/shard.json from the log of xcodebuild, and
//                          fails when a test of the shard did not run or did not pass
//   node shards.mjs check <root>           fails unless the shards in <root> ran each test once

import { readFileSync, readdirSync, writeFileSync, existsSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const screen = (test) => test.split('/')[0].endsWith('UITests');

/** The enabled test methods of the output of `xcodebuild -enumerate-tests` in JSON, sorted, each once. */
export function testsOf(enumeration) {
  if (enumeration.errors?.length > 0) throw new Error(`the enumeration failed: ${enumeration.errors.join('; ')}`);
  const tests = new Set();
  for (const value of enumeration.values ?? []) {
    // A class is listed alone when it has no test of its own, such as a base class of tests
    for (const { identifier } of value.enabledTests ?? []) {
      const name = identifier.replace(/\(\)$/, '');
      if (name.split('/').length === 3) tests.add(name);
    }
  }
  if (tests.size === 0) throw new Error('the enumeration found no test');
  return [...tests].sort();
}

/**
 * The tests of the shard `shard` of `shards`: what -only-testing takes (`only`), and the tests
 * that it runs (`mine`). The bundles of unit tests come first, then the tests of the screen, and
 * they are dealt in turn
 */
export function plan(all, shard, shards) {
  const units = [...new Set(all.filter((t) => !screen(t)).map((t) => t.split('/')[0]))].sort();
  units.push(...all.filter(screen));
  const only = units.filter((_, i) => i % shards === shard);
  const mine = all.filter((t) => only.includes(t) || only.includes(t.split('/')[0]));
  return { only, mine };
}

/**
 * What the log of xcodebuild tells of the tests: those that ran, those that passed (on the last
 * try), and those that failed and then passed on the retry (`-retry-tests-on-failure`)
 */
export function outcomes(log) {
  const tries = new Map();
  for (const m of log.matchAll(/Test Case '-\[(\w+)\.(\w+) (\w+)\]' (passed|failed)/g)) {
    const name = `${m[1]}/${m[2]}/${m[3]}`;
    tries.set(name, [...(tries.get(name) ?? []), m[4]]);
  }
  const ran = [...tries.keys()].sort();
  const passed = ran.filter((t) => tries.get(t).at(-1) === 'passed');
  const flaky = passed.filter((t) => tries.get(t).includes('failed'));
  return { ran, passed, flaky };
}

/**
 * Why the shards did not run each test once, or undefined when they did. Each shard tells all the
 * tests, the tests of its shard, and those that passed.
 */
export function shardsProblem(shards) {
  if (shards.length === 0) return 'no shard ran';
  const count = shards[0].shards;
  const indexes = shards.map((s) => s.shard).sort((a, b) => a - b);
  if (shards.some((s) => s.shards !== count) || indexes.join() !== [...Array(count).keys()].join()) {
    return `the shards ${indexes.join(', ')} ran, of ${shards.map((s) => s.shards).join(', ')}`;
  }
  const all = [...shards[0].all].sort();
  if (all.length === 0) return 'the shards found no test';
  for (const s of shards) {
    if ([...s.all].sort().join() !== all.join()) return `the shard ${s.shard} found other tests`;
    const left = s.mine.filter((t) => !s.passed.includes(t));
    if (left.length > 0) return `in the shard ${s.shard}, ${left[0]} did not pass`;
  }
  const ran = shards.flatMap((s) => s.mine).sort();
  const twice = ran.find((t, i) => ran[i + 1] === t);
  if (twice) return `${twice} ran in two shards`;
  const never = all.find((t) => !ran.includes(t));
  if (never) return `${never} ran in no shard`;
  if (ran.length !== all.length) return `${ran.length} tests ran, of ${all.length}`;
  return undefined;
}

function fail(message) {
  console.error(message);
  process.exit(1);
}

const lines = (file) => readFileSync(file, 'utf8').split('\n').filter(Boolean);

function planStep(enumeration, shard, shards, dir) {
  const [index, count] = [Number(shard), Number(shards)];
  if (!Number.isInteger(index) || !Number.isInteger(count) || index < 0 || index >= count) fail(`no shard ${shard} of ${shards}`);
  const all = testsOf(JSON.parse(readFileSync(enumeration, 'utf8')));
  const { only, mine } = plan(all, index, count);
  writeFileSync(join(dir, 'all.txt'), `${all.join('\n')}\n`);
  writeFileSync(join(dir, 'mine.txt'), `${mine.join('\n')}\n`);
  writeFileSync(join(dir, 'index.json'), `${JSON.stringify({ shard: index, shards: count })}\n`);
  console.error(`[shard ${index} of ${count}] ${mine.length} of the ${all.length} tests`);
  if (only.length > 0) console.log(only.join('\n'));
}

function resultStep(dir, log) {
  const { shard, shards } = JSON.parse(readFileSync(join(dir, 'index.json'), 'utf8'));
  const all = lines(join(dir, 'all.txt'));
  const mine = existsSync(join(dir, 'mine.txt')) ? lines(join(dir, 'mine.txt')) : [];
  const { ran, passed, flaky } = outcomes(readFileSync(log, 'utf8'));
  const result = { shard, shards, all, mine, passed: passed.filter((t) => mine.includes(t)), flaky };
  writeFileSync(join(dir, 'shard.json'), `${JSON.stringify(result, null, 2)}\n`);
  // The tests that passed only on the rerun. On main, each opens an issue (scripts/main-failures.mjs)
  writeFileSync(join(dir, 'reruns.txt'), flaky.map((t) => `${t}\n`).join(''));
  const other = ran.find((t) => !mine.includes(t));
  if (other) fail(`[shard ${shard} of ${shards}] ${other} ran, and is not of this shard`);
  const left = mine.filter((t) => !result.passed.includes(t));
  if (left.length > 0) fail(`[shard ${shard} of ${shards}] did not run or did not pass:\n${left.join('\n')}`);
  if (flaky.length > 0) {
    console.log(`=== [shard ${shard} of ${shards}] Flaky: these ${flaky.length} tests failed on the first try, and passed on the second ===`);
    console.log(flaky.join('\n'));
    // A note on the page of the run in GitHub Actions, so that a flaky test is seen without the log
    if (process.env.GITHUB_ACTIONS === 'true') {
      for (const t of flaky) console.log(`::warning title=Flaky test in the simulator::${t} failed on the first try, and passed on the second`);
    }
  }
  console.log(`[shard ${shard} of ${shards}] ${mine.length} tests passed`);
}

function checkStep(root) {
  const shards = existsSync(root)
    ? readdirSync(root)
        .filter((d) => existsSync(join(root, d, 'shard.json')))
        .map((d) => JSON.parse(readFileSync(join(root, d, 'shard.json'), 'utf8')))
    : [];
  const problem = shardsProblem(shards);
  if (problem) fail(`The tests did not each run once: ${problem}`);
  console.log(`The ${shards.length} shards ran each of the ${shards[0].all.length} tests once`);
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const [step, ...rest] = process.argv.slice(2);
  try {
    if (step === 'plan' && rest.length === 4) planStep(...rest);
    else if (step === 'result' && rest.length === 2) resultStep(...rest);
    else if (step === 'check' && rest.length === 1) checkStep(...rest);
    else fail('usage: node shards.mjs plan <enumeration.json> <shard> <shards> <dir> | result <dir> <log> | check <root>');
  } catch (error) {
    fail(error.message);
  }
}
