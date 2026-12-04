// Splits the tests of outliner-ios into shards, reads what a shard ran, and checks that the shards
// together ran each test once (coverage.sh). The CI runs each shard in a job of its own, with
// PETA_IOS_SHARD and PETA_IOS_SHARDS (.github/workflows/ci.yml); here, one shard runs them all.
//
// A test is named "<bundle>/<class>/<method>", as -only-testing of xcodebuild names it. The build
// lists the tests from the symbols of the bundles (`list`), with no simulator: listing them in the
// simulator took minutes in each shard. A bundle of unit tests stays whole in one shard: its tests
// take seconds, and each bundle that a shard runs starts in the simulator once more. The tests of
// the screen (a bundle whose name ends with UITests) are dealt one by one: one class of them takes
// most of the time of the run. test-times.json holds the seconds of each test, measured in the CI,
// to balance the shards; a test that it does not know counts 20 seconds.
//
// Usage, in this folder:
//   node shards.mjs list <symbols> <tests.txt>   lists the tests from `nm` of the bundles, demangled
//   node shards.mjs plan <tests.txt> <shard> <shards> <dir>   writes the tests and those of the shard
//                          into <dir>, and prints the arguments of xcodebuild, one a line
//   node shards.mjs result <dir> <tests.json>   writes <dir>/shard.json and <dir>/reruns.txt from
//                          the tests of the result bundle (`xcresulttool get test-results tests`),
//                          and fails when a test of the shard did not run or did not pass, or a test
//                          of another shard ran
//   node shards.mjs check <root>           fails unless the shards in <root> ran each test once

import { readFileSync, readdirSync, writeFileSync, existsSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = resolve(fileURLToPath(import.meta.url), '..');

const screen = (test) => test.split('/')[0].endsWith('UITests');

/**
 * The tests in the output of `nm` on the bundles, demangled: each method test…() without an
 * argument that a class gives to Objective-C, where XCTest looks for tests. Sorted, each once
 */
export function testsOf(symbols) {
  const tests = new Set();
  for (const m of symbols.matchAll(/^@objc (\w+)\.(\w+)\.(test\w*)\(\)/gm)) tests.add(`${m[1]}/${m[2]}/${m[3]}`);
  if (tests.size === 0) throw new Error('the bundles have no test');
  return [...tests].sort();
}

// The seconds that a bundle of unit tests takes to start in the simulator, and that a test takes
// when test-times.json does not know it
const START = 40;
const UNKNOWN = 20;

/**
 * The tests of the shard `shard` of `shards`: the arguments of xcodebuild (`args`), and the tests
 * that it runs (`mine`). Each bundle of unit tests and each test of the screen goes, the longest
 * first, to the shard with the least time so far (`times`: the seconds of each test). The last
 * shard runs all but what the others run (-skip-testing), so that a test that the list missed still
 * runs, and the check of the shards then fails on it
 */
export function plan(all, shard, shards, times) {
  const units = new Map();
  for (const t of all) {
    const unit = screen(t) ? t : t.split('/')[0];
    units.set(unit, (units.get(unit) ?? (screen(t) ? 0 : START)) + (times[t] ?? UNKNOWN));
  }
  const load = Array(shards).fill(0);
  const of = Array.from({ length: shards }, () => []);
  for (const [unit, weight] of [...units].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]))) {
    const least = load.indexOf(Math.min(...load));
    load[least] += weight;
    of[least].push(unit);
  }
  const inUnit = (unit) => (t) => t === unit || t.split('/')[0] === unit;
  if (shards === 1) return { mine: all, args: [] };
  if (shard < shards - 1) {
    return { mine: all.filter((t) => of[shard].some((u) => inUnit(u)(t))), args: of[shard].sort().map((u) => `-only-testing:${u}`) };
  }
  const others = of.slice(0, -1).flat().sort();
  return { mine: all.filter((t) => !others.some((u) => inUnit(u)(t))), args: others.map((u) => `-skip-testing:${u}`) };
}

/**
 * What the result bundle tells of the tests (the JSON of `xcrun xcresulttool get test-results
 * tests`): those that ran, those that passed (on the last try), and those that failed and then
 * passed on the retry (`-retry-tests-on-failure`). Not the log of xcodebuild: the app writes into
 * the same output, and once split the line of the result of a test, which then did not run (#1583)
 */
export function outcomes(results) {
  const ran = [];
  const passed = [];
  const flaky = [];
  const walk = (node, bundle, suite) => {
    if (node.nodeType === 'Test Case') {
      if (node.result !== 'Passed' && node.result !== 'Failed') return;
      const name = `${bundle}/${suite}/${node.name.replace(/\(\)$/, '')}`;
      ran.push(name);
      if (node.result === 'Passed') passed.push(name);
      if (node.result === 'Passed' && (node.children ?? []).some((r) => r.nodeType === 'Repetition' && r.result === 'Failed')) flaky.push(name);
      return;
    }
    const inBundle = node.nodeType?.endsWith('test bundle') ? node.name : bundle;
    const inSuite = node.nodeType === 'Test Suite' ? node.name : suite;
    for (const child of node.children ?? []) walk(child, inBundle, inSuite);
  };
  for (const node of results.testNodes) walk(node);
  return { ran: ran.sort(), passed: passed.sort(), flaky: flaky.sort() };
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

function planStep(list, shard, shards, dir) {
  const [index, count] = [Number(shard), Number(shards)];
  if (!Number.isInteger(index) || !Number.isInteger(count) || index < 0 || index >= count) fail(`no shard ${shard} of ${shards}`);
  const all = lines(list);
  const times = JSON.parse(readFileSync(join(HERE, 'test-times.json'), 'utf8'));
  const { mine, args } = plan(all, index, count, times);
  writeFileSync(join(dir, 'all.txt'), `${all.join('\n')}\n`);
  writeFileSync(join(dir, 'mine.txt'), mine.map((t) => `${t}\n`).join(''));
  writeFileSync(join(dir, 'index.json'), `${JSON.stringify({ shard: index, shards: count })}\n`);
  console.error(`[shard ${index} of ${count}] ${mine.length} of the ${all.length} tests`);
  if (args.length > 0) console.log(args.join('\n'));
}

function listStep(symbols, out) {
  writeFileSync(out, `${testsOf(readFileSync(symbols, 'utf8')).join('\n')}\n`);
}

function resultStep(dir, results) {
  const { shard, shards } = JSON.parse(readFileSync(join(dir, 'index.json'), 'utf8'));
  const all = lines(join(dir, 'all.txt'));
  const mine = existsSync(join(dir, 'mine.txt')) ? lines(join(dir, 'mine.txt')) : [];
  const text = readFileSync(results, 'utf8');
  const { ran, passed, flaky } = outcomes(text.trim() === '' ? { testNodes: [] } : JSON.parse(text));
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
    if (step === 'list' && rest.length === 2) listStep(...rest);
    else if (step === 'plan' && rest.length === 4) planStep(...rest);
    else if (step === 'result' && rest.length === 2) resultStep(...rest);
    else if (step === 'check' && rest.length === 1) checkStep(...rest);
    else fail('usage: node shards.mjs list <symbols> <tests.txt> | plan <tests.txt> <shard> <shards> <dir> | result <dir> <tests.json> | check <root>');
  } catch (error) {
    fail(error.message);
  }
}
