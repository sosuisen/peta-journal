// Runs every test of outliner-android with code coverage: the tests of the JVM (app/src/test) and
// the tests on a device (app/src/androidTest). Prints the lines covered of each file, and fails
// when less than 90% of the lines are covered. app/build.gradle.kts holds the floor and what is
// measured. Run generate.sh first. It needs ANDROID_HOME and Node.
//
// Usage, in this folder:
//   node coverage.mjs          all three steps below, on this machine
//   node coverage.mjs build    the tests of the JVM, and the app and its tests for a device, built
//                              with the counting of the lines
//   node coverage.mjs device   the tests on the device that adb sees, or in an emulator of this
//                              machine, without a window. The emulator stops at the end
//   node coverage.mjs report   adds up what the tests counted, and fails under the floor
//
// The tests on the device can be split into shards (the numShards of the test runner of Android):
// each test runs in one shard. Here, PETA_ANDROID_EMULATORS=2 starts two emulators, and runs one
// shard in each, at the same time. The CI runs each shard in a job of its own, with
// PETA_ANDROID_SHARD and PETA_ANDROID_SHARDS (.github/workflows/ci.yml). The report checks that
// the shards together ran each test once. PETA_ANDROID_AVD names the emulator, as
// `emulator -list-avds` names it; without it, the first one.
//
// When tests on the device fail, it runs only those tests once more, in their shard, and passes
// when they pass then (the developer decided, 2026-11-28). On the emulator of the CI, a test
// sometimes fails for the emulator alone. The log keeps the first failure, and names each test
// that passed only the second time. Why not longer waits: they would make every run slower.

import { spawn, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, openSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:net';
import { homedir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = resolve(fileURLToPath(import.meta.url), '..');
const APP = 'com.sosuisha.petajournal';
const RUNNER = `${APP}.test/androidx.test.runner.AndroidJUnitRunner`;
const APKS = ['app/build/outputs/apk/debug/app-debug.apk', 'app/build/outputs/apk/androidTest/debug/app-debug-androidTest.apk'];
// What each shard leaves: the counts of the lines, the output of the runner, the tests it ran and
// the log of the device. The coverage task of app/build.gradle.kts reads the counts here
export const DEVICE_TESTS = 'app/build/device-tests';
// The counts are written by the app, in its own folder, and read with run-as: the app is debuggable
const COUNTS = 'coverage.ec';
const EXE = process.platform === 'win32' ? '.exe' : '';
const GRADLEW = process.platform === 'win32' ? 'gradlew.bat' : './gradlew';

/** The output of `am instrument -r`, read line by line: the tests, and how the run ended. */
export class Instrumentation {
  tests = new Map();
  #values = {};
  #key;
  #result = {};
  code;

  /** Reads one line of the output, which came at `now` (ms). */
  push(line, now = Date.now()) {
    line = line.replace(/\r$/, '');
    const status = line.match(/^INSTRUMENTATION_(STATUS|RESULT): ([^=]+)=(.*)$/);
    const code = line.match(/^INSTRUMENTATION_STATUS_CODE: (-?\d+)$/);
    const end = line.match(/^INSTRUMENTATION_CODE: (-?\d+)$/);
    if (status) {
      const values = status[1] === 'STATUS' ? this.#values : this.#result;
      this.#key = [values, status[2]];
      values[status[2]] = status[3];
    } else if (code) {
      this.#block(Number(code[1]), now);
      this.#key = undefined;
    } else if (end) {
      this.code = Number(end[1]);
      this.#key = undefined;
    } else if (this.#key) {
      const [values, key] = this.#key;
      values[key] += `\n${line}`;
    }
  }

  #block(code, now) {
    const { class: className, test, stack, numtests } = this.#values;
    this.#values = {};
    if (numtests !== undefined) this.numtests = Number(numtests);
    if (!className || !test) return;
    const name = `${className}#${test}`;
    if (code === 1) {
      this.tests.set(name, { name, status: 'running', started: now });
      return;
    }
    const known = this.tests.get(name) ?? { name, started: now };
    const status = { 0: 'passed', '-1': 'failed', '-2': 'failed', '-3': 'ignored', '-4': 'skipped' }[code] ?? 'failed';
    this.tests.set(name, { ...known, status, ended: now, stack });
  }

  /** The tests that did not pass, as `class#method`. */
  failed() {
    return [...this.tests.values()].filter((t) => t.status === 'failed').map((t) => t.name);
  }

  /**
   * Why the run is not whole, or undefined when it is: the runner ended its run, every test that
   * started ended, and as many tests ran as it said it would run. A crash of the app ends the run
   * early, and the tests after it never run.
   */
  broken() {
    const stream = this.#result.stream ?? '';
    if (this.#result.shortMsg) return `the run ended early: ${this.#result.shortMsg}`;
    if (this.code !== -1) return `the runner ended with the code ${this.code}`;
    if (!/^(OK \(\d+ tests?\)|FAILURES!!!)$/m.test(stream)) return 'the runner told no result';
    const running = [...this.tests.values()].filter((t) => t.status === 'running');
    if (running.length > 0) return `a test did not end: ${running[0].name}`;
    if (this.numtests !== undefined && this.tests.size !== this.numtests) {
      return `${this.tests.size} of ${this.numtests} tests ran`;
    }
    return undefined;
  }
}

/** Reads the whole output of `am instrument -r`. */
export function instrumentation(text) {
  const run = new Instrumentation();
  for (const line of text.split('\n')) run.push(line);
  return run;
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

function sdk(...path) {
  const home = process.env.ANDROID_HOME;
  if (!home) fail('ANDROID_HOME is not set');
  return join(home, ...path);
}

const adbPath = () => sdk('platform-tools', `adb${EXE}`);

/**
 * Runs adb on the device `serial`, and resolves to its output. Binary output stays a Buffer. It
 * does not wait in this process, so that the shards on other devices go on meanwhile.
 */
function adb(serial, args, { binary = false, check = true } = {}) {
  return new Promise((done) => {
    const child = spawn(adbPath(), serial ? ['-s', serial, ...args] : args);
    const out = [];
    const err = [];
    child.stdout.on('data', (chunk) => out.push(chunk));
    child.stderr.on('data', (chunk) => err.push(chunk));
    child.on('error', (e) => err.push(Buffer.from(String(e))));
    child.on('close', (status) => {
      const stdout = binary ? Buffer.concat(out) : Buffer.concat(out).toString('utf8');
      if (check && status !== 0) fail(`adb ${args.join(' ')} failed:\n${stdout}${Buffer.concat(err)}`);
      done(stdout);
    });
  });
}

function gradle(args) {
  console.log(`$ ${GRADLEW} ${args.join(' ')}`);
  const ran = spawnSync(GRADLEW, args, { cwd: HERE, stdio: 'inherit', shell: process.platform === 'win32' });
  if (ran.status !== 0) process.exit(1);
}

/** The devices that adb sees, ready to use. */
const devices = async () =>
  (await adb(undefined, ['devices']))
    .split('\n')
    .slice(1)
    .map((l) => l.trim().split(/\s+/))
    .filter(([, state]) => state === 'device')
    .map(([serial]) => serial);

/** The kind of the device or of the emulator, such as x86_64, for `-Pabi` of the build. */
async function abiOf({ serial, avd }) {
  if (serial) return (await adb(serial, ['shell', 'getprop', 'ro.product.cpu.abi'])).trim();
  const home = process.env.ANDROID_AVD_HOME ?? join(homedir(), '.android', 'avd');
  const config = join(home, `${avd}.avd`, 'config.ini');
  return existsSync(config) ? readFileSync(config, 'utf8').match(/^abi\.type\s*=\s*(\S+)/m)?.[1] : undefined;
}

/** The kind that PETA_ANDROID_ABIS names, as boltffi names it, when it names one. */
function abiOfGenerate() {
  const abis = (process.env.PETA_ANDROID_ABIS ?? '').split(/\s+/).filter(Boolean);
  return abis.length === 1 ? ({ arm64: 'arm64-v8a' }[abis[0]] ?? abis[0]) : undefined;
}

// Packs the core only for the kind of the device: each one is about 70MB
function build(abi) {
  // The counts of an earlier run would be taken for this one
  rmSync(join(HERE, 'app/build/outputs/unit_test_code_coverage'), { recursive: true, force: true });
  gradle([':app:coverageBuild', ...(abi ? [`-Pabi=${abi}`] : [])]);
}

const freePort = (port) =>
  new Promise((done) => {
    const server = createServer();
    server.once('error', () => done(false));
    server.listen(port, '127.0.0.1', () => server.close(() => done(true)));
  });

/**
 * Starts `count` emulators of `avd` without a window. Each one has a port of its own, and they share
 * the AVD read only. Resolves to their serials, once they are started; they stop when this ends.
 */
async function startEmulators(avd, count) {
  const taken = new Set(await devices());
  const serials = [];
  for (let port = 5554; serials.length < count && port < 5682; port += 2) {
    const serial = `emulator-${port}`;
    if (!taken.has(serial) && (await freePort(port)) && (await freePort(port + 1))) serials.push(serial);
  }
  mkdirSync(join(HERE, 'build'), { recursive: true });
  const started = serials.map((serial) => {
    const port = serial.split('-')[1];
    const log = join(HERE, 'build', `emulator-${port}.log`);
    const args = ['-avd', avd, '-port', port, '-no-window', '-no-audio', '-no-boot-anim', '-no-snapshot'];
    if (count > 1) args.push('-read-only');
    const child = spawn(sdk('emulator', `emulator${EXE}`), args, { stdio: ['ignore', openSync(log, 'w'), openSync(log, 'a')] });
    child.exited = false;
    child.gone = new Promise((done) => child.on('exit', () => done((child.exited = true))));
    return { serial, log, child, start: Date.now() };
  });
  const stop = () => started.forEach(({ child }) => child.exited || child.kill());
  process.on('exit', stop);
  stopping.push(async () => {
    stop();
    await Promise.all(started.map(({ child }) => child.gone));
  });
  for (const signal of ['SIGINT', 'SIGTERM']) process.on(signal, () => process.exit(1));
  return started;
}

// Stops the emulators that this started, and resolves once they are gone: adb would still see one
// for a moment, and the next run would take it
const stopping = [];
const stopEmulators = () => Promise.all(stopping.map((stop) => stop()));

const sleep = (ms) => new Promise((done) => setTimeout(done, ms));

/** Waits until the emulator has started, and readies it for the tests. */
async function ready({ serial, log, child, start }) {
  while ((await adb(serial, ['shell', 'getprop', 'sys.boot_completed'], { check: false })).trim() !== '1') {
    if (child.exited || Date.now() - start > 600_000) {
      console.log(readFileSync(log, 'utf8').split('\n').slice(-30).join('\n'));
      fail(`The emulator ${serial} did not start. The whole log is in ${log}`);
    }
    await sleep(2000);
  }
  console.log(`The emulator ${serial} started in ${Math.round((Date.now() - start) / 1000)} s`);
  // A new emulator may show its lock screen, and no app can start under it
  await adb(serial, ['shell', 'input', 'keyevent', '82']);
  // A slow start makes the launcher not answer in time, and Android asks about it in a dialog.
  // The dialog takes the focus from the app, and Android lets only the app with the focus read
  // the clipboard: every test of the paste failed on a runner of the CI with that dialog up
  await adb(serial, ['shell', 'settings', 'put', 'global', 'hide_error_dialogs', '1']);
  // Keeps the log of the whole run, to read after a test failed
  await adb(serial, ['logcat', '-G', '16M']);
  // No animations: a test waits for each one to end, and the emulator draws them without a GPU
  for (const scale of ['window_animation_scale', 'transition_animation_scale', 'animator_duration_scale']) {
    await adb(serial, ['shell', 'settings', 'put', 'global', scale, '0']);
  }
}

/**
 * Runs the tests of `args` on the device, and prints the result of each test as it ends, after
 * `name`. Without `name`, it prints nothing.
 */
function instrument(serial, args, out, name) {
  return new Promise((done) => {
    const run = new Instrumentation();
    const child = spawn(adbPath(), ['-s', serial, 'shell', 'am', 'instrument', '-w', '-r', ...args, RUNNER]);
    let text = '';
    let rest = '';
    child.stdout.setEncoding('utf8').on('data', (chunk) => {
      text += chunk;
      const lines = (rest + chunk).split('\n');
      rest = lines.pop();
      for (const line of lines) {
        const before = new Map(run.tests);
        run.push(line);
        for (const [test, t] of run.tests) {
          if (name !== undefined && t.ended !== undefined && before.get(test)?.ended === undefined) {
            console.log(`${name} ${t.status} ${((t.ended - t.started) / 1000).toFixed(1)} s ${test}`);
          }
        }
      }
    });
    child.stderr.setEncoding('utf8').on('data', (chunk) => (text += chunk));
    child.on('close', () => {
      if (rest) run.push(rest);
      writeFileSync(out, text);
      done(run);
    });
  });
}

/** The tests that the runner would run with `args`, without running them. */
async function listed(serial, args, out) {
  const run = await instrument(serial, ['-e', 'log', 'true', ...args], out);
  const why = run.broken();
  if (why) fail(`The tests could not be listed on ${serial}: ${why}. The output is in ${out}`);
  return [...run.tests.keys()];
}

/** Takes the counts of the lines that the app wrote, and leaves none on the device. */
async function takeCounts(serial, to) {
  const counts = await adb(serial, ['exec-out', 'run-as', APP, 'cat', COUNTS], { binary: true, check: false });
  await adb(serial, ['shell', 'run-as', APP, 'rm', '-f', COUNTS], { check: false });
  if (!counts || counts.length === 0) return false;
  writeFileSync(to, counts);
  return true;
}

/**
 * The tests that failed, each with the start of its failure, and what Android said about the
 * clipboard and which window has the focus: Android lets only the app with the focus read the
 * clipboard. The whole log of the device goes to logcat-<try>.txt, which the CI keeps (#1279)
 */
async function showFailures(serial, run, dir, attempt) {
  writeFileSync(join(dir, `logcat-${attempt}.txt`), await adb(serial, ['logcat', '-d'], { check: false }));
  for (const t of run.tests.values()) {
    if (t.status !== 'failed' && t.status !== 'running') continue;
    console.log(`${t.name} ${t.status === 'running' ? '(did not end)' : ''}`);
    if (t.stack) console.log(t.stack.split('\n').slice(0, 6).join('\n'));
  }
  const logcat = await adb(serial, ['logcat', '-d'], { check: false });
  console.log(logcat.split('\n').filter((l) => /clipboard/i.test(l)).slice(-20).join('\n'));
  const windows = await adb(serial, ['shell', 'dumpsys', 'window'], { check: false });
  console.log(windows.split('\n').filter((l) => /mCurrentFocus|mFocusedApp/.test(l)).join('\n'));
}

/** The seconds of each test, one `class#method<TAB>result<TAB>seconds` on each line. */
const timesOf = (run) =>
  [...run.tests.values()]
    .map((t) => `${t.name}\t${t.status}\t${t.ended === undefined ? '' : ((t.ended - t.started) / 1000).toFixed(3)}\n`)
    .join('');

/** Runs the shard `shard` of `shards` on the device. Fails the whole run when it does not pass. */
async function runShard(serial, shard, shards) {
  const name = `[shard ${shard} of ${shards}]`;
  const dir = join(HERE, DEVICE_TESTS, `shard-${shard}`);
  rmSync(dir, { recursive: true, force: true });
  mkdirSync(dir, { recursive: true });
  // A clean app, as the Android Gradle plugin installs it for its tests
  for (const pkg of [APP, `${APP}.test`]) await adb(serial, ['uninstall', pkg], { check: false });
  for (const apk of APKS) await adb(serial, ['install', '-r', '-t', join(HERE, apk)]);

  const sharding = shards > 1 ? ['-e', 'numShards', String(shards), '-e', 'shardIndex', String(shard)] : [];
  const all = await listed(serial, [], join(dir, 'all.txt'));
  const mine = await listed(serial, sharding, join(dir, 'listed.txt'));
  console.log(`${name} ${mine.length} of the ${all.length} tests on the device, on ${serial}`);

  const counting = ['-e', 'coverage', 'true', '-e', 'coverageFile', `/data/data/${APP}/${COUNTS}`];
  const first = await instrument(serial, [...counting, ...sharding], join(dir, 'first-try.txt'), name);
  writeFileSync(join(dir, 'first-try.tsv'), timesOf(first));
  const wrote = await takeCounts(serial, join(dir, 'coverage-first-try.ec'));
  // An ignored test, or one whose assumption did not hold, does not fail the run, as in JUnit
  const passed = (run) => [...run.tests.values()].filter((t) => t.status !== 'failed' && t.status !== 'running').map((t) => t.name);
  const result = { shard, shards, all, mine, passed: passed(first), flaky: [] };
  const save = () => writeFileSync(join(dir, 'shard.json'), `${JSON.stringify(result, null, 2)}\n`);
  save();

  const broken = first.broken() ?? (first.tests.size !== mine.length ? `${first.tests.size} of ${mine.length} tests ran` : undefined);
  const failed = first.failed();
  if (!broken && failed.length === 0) {
    if (!wrote) fail(`${name} The tests wrote no counts of the lines`);
    return result;
  }
  console.log(`=== ${name} The first try failed ===`);
  await showFailures(serial, first, dir, 'first-try');
  // A run that ended early left tests that never ran. A second try of the failed ones alone would
  // pass without them
  if (broken) fail(`${name} The first try is not whole (${broken}), and is not tried again`);
  if (!wrote) {
    // The second try alone would cover too few lines, and fail on the floor
    fail(`${name} The first try wrote no counts of the lines, and is not tried again`);
  }
  console.log(`=== ${name} Second try: only the ${failed.length} tests on the device that failed, once more ===`);
  console.log(failed.join('\n'));
  const second = await instrument(serial, [...counting, '-e', 'class', failed.join(',')], join(dir, 'second-try.txt'), name);
  writeFileSync(join(dir, 'second-try.tsv'), timesOf(second));
  await takeCounts(serial, join(dir, 'coverage-second-try.ec'));
  const stillBroken = second.broken() ?? (second.tests.size !== failed.length ? `${second.tests.size} of ${failed.length} tests ran` : undefined);
  if (stillBroken || second.failed().length > 0) {
    console.log(`=== ${name} The second try failed too ===`);
    await showFailures(serial, second, dir, 'second-try');
    fail(`${name} The second try failed${stillBroken ? `: ${stillBroken}` : ''}`);
  }
  result.passed = [...new Set([...result.passed, ...passed(second)])];
  result.flaky = failed;
  save();
  // The tests that passed only on the second try. On main, each opens an issue
  // (scripts/main-failures.mjs, #1524)
  writeFileSync(join(dir, 'reruns.txt'), failed.map((t) => `${t}\n`).join(''));
  console.log(`=== ${name} Flaky: these ${failed.length} tests failed on the first try, and passed on the second ===`);
  console.log(failed.join('\n'));
  // A note on the page of the run in GitHub Actions, so that a flaky test is seen without the log
  if (process.env.GITHUB_ACTIONS === 'true') {
    for (const test of failed) {
      console.log(`::warning title=Flaky test on the device::${test} failed on the first try, and passed on the second`);
    }
  }
  return result;
}

/** The shards that this machine runs, and how many there are in all. */
function shardsHere() {
  const count = (name, fallback) => {
    const value = process.env[name];
    if (value === undefined || value === '') return fallback;
    if (!/^\d+$/.test(value)) fail(`${name} is not a number: ${value}`);
    return Number(value);
  };
  const emulators = count('PETA_ANDROID_EMULATORS', 1);
  const shard = count('PETA_ANDROID_SHARD', undefined);
  const shards = count('PETA_ANDROID_SHARDS', shard === undefined ? emulators : undefined);
  if (shards === undefined) fail('PETA_ANDROID_SHARD needs PETA_ANDROID_SHARDS');
  const here = shard === undefined ? [...Array(shards).keys()] : [shard];
  if (here.some((s) => s >= shards) || emulators < 1) fail(`no shard ${here.join(', ')} of ${shards}`);
  if (here.length !== emulators && shard === undefined) fail(`${shards} shards need as many emulators, not ${emulators}`);
  return { here, shards };
}

/**
 * The devices for the shards of this machine: those that adb sees, or emulators that this starts.
 * Resolves to { abi, serials }: `serials` resolves once the devices are ready.
 */
async function devicesFor(count) {
  const seen = await devices();
  if (seen.length > 0) {
    if (seen.length < count) fail(`${count} shards need ${count} devices, and adb sees ${seen.length}`);
    const serials = seen.slice(0, count);
    return { abi: await abiOf({ serial: serials[0] }), serials: Promise.resolve(serials) };
  }
  const avd =
    process.env.PETA_ANDROID_AVD ||
    spawnSync(sdk('emulator', `emulator${EXE}`), ['-list-avds'], { encoding: 'utf8' })
      .stdout.split('\n')
      .map((l) => l.trim())
      .find((l) => l && !l.startsWith('INFO'));
  if (!avd) fail('adb sees no device, and this machine has no emulator. README.md says how to make one');
  console.log(`Emulator: ${avd}${count > 1 ? `, ${count} of it` : ''}`);
  const started = await startEmulators(avd, count);
  if (started.length < count) fail(`no free port for ${count} emulators`);
  const serials = (async () => {
    for (const emulator of started) await ready(emulator);
    return started.map((e) => e.serial);
  })();
  return { abi: await abiOf({ avd }), serials };
}

async function device(serials, { here, shards }) {
  // A shard of an earlier run would be taken for this one, when this machine runs them all
  if (here.length === shards) rmSync(join(HERE, DEVICE_TESTS), { recursive: true, force: true });
  for (const apk of APKS) if (!existsSync(join(HERE, apk))) fail(`${apk} is not built: run node coverage.mjs build`);
  await Promise.all(here.map((shard, i) => runShard(serials[i], shard, shards)));
}

function report() {
  const root = join(HERE, DEVICE_TESTS);
  const shards = existsSync(root)
    ? readdirSync(root)
        .filter((d) => existsSync(join(root, d, 'shard.json')))
        .map((d) => JSON.parse(readFileSync(join(root, d, 'shard.json'), 'utf8')))
    : [];
  const problem = shardsProblem(shards);
  if (problem) fail(`The tests on the device did not each run once: ${problem}`);
  console.log(`The ${shards.length} shards ran each of the ${shards[0].all.length} tests on the device once`);
  gradle([':app:coverage']);
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const [step = 'all', ...rest] = process.argv.slice(2);
  if (rest.length > 0 || !['all', 'build', 'device', 'report'].includes(step)) {
    fail('usage: node coverage.mjs [build | device | report]');
  }
  if (step === 'build') build(abiOfGenerate());
  if (step === 'report') report();
  if (step === 'device' || step === 'all') {
    const plan = shardsHere();
    // The emulators start while the app is built
    const { abi, serials } = await devicesFor(plan.here.length);
    if (step === 'all') build(abi);
    await device(await serials, plan);
    await stopEmulators();
    if (step === 'all') report();
    process.exit(0);
  }
}
