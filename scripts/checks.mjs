// The checks of each CI job, in one place. The CI runs them with `node scripts/checks.mjs run <job>`,
// after the job has installed its tools. The hook before a pull request (.claude/hooks) runs the
// same checks on a developer's machine, for the jobs that the changed files touch.
//
// Usage:
//   node scripts/checks.mjs run <job>          runs the checks of the job
//   node scripts/checks.mjs run <job> --result also prints the result as one line of JSON
//   node scripts/checks.mjs publish <job>...   runs the publish stages of what the jobs use
//   node scripts/checks.mjs jobs <file>...     prints the jobs that the files touch
//                                              (a beta job is left out, and named on stderr)
//   node scripts/checks.mjs changed <event> [<head>]
//                                              prints the files that the plan job of the CI counts
//                                              for the event of the run (`changedFiles`)
//   node scripts/checks.mjs log                prints the log that the hook writes for HEAD
//
// Only a step for another OS (`os`) is skipped on a developer's machine, and reported. In the CI
// (CI=true), it fails the job, so that no check is skipped there without a sign. Run by hand on
// Windows, a step for macOS runs on the Mac of the developer when there is one (scripts/mac.mjs).
// Everything else that a step needs can be set up on any machine: a program given by an
// environment variable (`needs`), a program on the PATH, a file (`programs`). Without it, the step
// fails everywhere.
//
// The hook skips more (ADR 086): it uses no other machine, and it skips two marks of steps. The
// required `ci` check of the CI runs them all.
// - `screen: true`: the step touches the screen, and the developer could not use the PC meanwhile.
// - `ciOnly: true`: the hook leaves the step to the CI. It is too heavy for the hook, such as the
//   tests in an emulator, or the CI runs it faster than this machine: the steps of
//   outliner-android (#1342), the tests of outliner-ios in the simulator and their coverage (#1586),
//   the e2e tests of outliner-react, and the coverage steps of journal, client and emacs-e2e,
//   which run the same tests once more (#1343). It touches no screen. A
//   mark needs the consent of the developer, and scripts/verification.test.mjs guards the list.
//
// A job can name the jobs that go on with its checks (`then`). The CI runs each of them as a job of
// its own after it, to run them at the same time on more runners: outliner-android runs its tests
// on the device in shards, and outliner-ios its tests in the simulator. Anywhere else, the job runs their steps after its own, on this machine,
// and nothing picks them alone (`jobsFor`). By hand, `run <job> --alone` runs the job without them, and each of
// them can then run as a stage of its own; a job with shards (`shards`) runs one of them with
// `--shard <number>`, in the split of the matrix of the CI (#1558).
//
// A job can be beta (`beta: true`, ADR 092). Neither the hook nor the CI runs a beta job, whatever
// files changed: the rule that picks the jobs (`jobsFor`) leaves it out, and says so. Its steps
// stay, to be run by hand (`run <job>`) when its module is changed. The pull request tells the
// result, as no check shows it. A flag needs the consent of the developer and an ADR. No job is
// beta now: outliner-ios lost its flag with ADR 100 (#1481).
//
// Each job names the folders of the modules that it checks (`modules`) and the files or folders of
// the APIs of other modules that they use at runtime (`uses`), by hand (ADR 100 (2)). The crates
// that its Rust modules depend on through a path come from `cargo metadata`, and are not written.
// On a pull request, the hook and the CI pick a job when a changed file is in one of its modules
// (the deepest module that holds the file), in its `uses`, in such a crate, or in what every job
// depends on (`EVERY_JOB`) (ADR 100 (3), `selects`). A job with no module is picked by no file: a
// job that only publishes is brought by the jobs that use it. On a push to main, the CI picks every
// job. scripts/verification.test.mjs checks that every module is in a job, that every reference
// from a module to outside its folder picks its job, and that every path of `uses` exists (ADR 100
// (4)).
//
// A step can be a publish stage (`publish: true`, ADR 101): it writes into the `dist/` of the module
// of its job what the other modules build with. Only it makes that `dist/`. A job names in `uses`
// the files of other modules whose `dist/` it needs. A file in the `dist/` of a module is not
// committed: for picking the job, it stands for the whole module. The jobs whose `dir` holds one of them publish for it
// (`publishersOf`). A job that publishes for one platform names in `publishes` the folder it
// writes (`dist/apple`, `dist/android`, `dist/csharp`): only a file in that folder brings it. `jobsFor` picks
// them too, and, anywhere but in the CI, `runJob` runs their publish stages before the first step
// of the job that runs, each once in this process. The hook skips a publish stage as it skips a step (`ciOnly`, `screen`, another OS), and names it. In the
// CI, the job that publishes hands its `dist/` to the others as an artifact of the same run.

import { execFileSync, spawn, spawnSync } from 'node:child_process';
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { arch } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { RESULT, macOf } from './mac.mjs';

export const ROOT = resolve(fileURLToPath(import.meta.url), '..', '..');

const EXE = process.platform === 'win32' ? '.exe' : '';

// What every job depends on (ADR 100 (3)): a change to one of them picks every job. A folder ends
// with a slash
export const EVERY_JOB = [
  '.github/workflows/ci.yml',
  '.github/actions/',
  '.claude/hooks/verify-before-pr.mjs',
  'scripts/checks.mjs',
  'rust-toolchain.toml',
];
// The REST API of journal-server, for the jobs whose tests talk to a real server (ADR 100 (2)):
// the server, and the crate of the types of its requests and answers
const REST_API = ['journal/journal-server/', 'journal/journal-api-types/'];
// The examples of the common tests (ADR 089), that the test of each shell reads. A test reads them,
// so ADR 100 does not ask for them in `uses`; they stay, as they picked the shells before #1489
const COMMON_TESTS = 'client/tools/shell-check/common/';
// The folders of the screen tests of every shell, from `tests` under `[waits]` of its rules in
// shell-check. The `cargo test` of the client job checks the time waits in them (#1602), so a
// change to them picks that job. Read from the rules, so that a folder is named in one place
function screenTests() {
  const rules = join(ROOT, 'client', 'tools', 'shell-check', 'rules');
  return readdirSync(rules)
    .filter((name) => name.endsWith('.toml'))
    .flatMap((name) => {
      const tests = readFileSync(join(rules, name), 'utf8').match(/^\[waits\]\r?\ntests = \[([^\]]*)\]/m)?.[1] ?? '';
      return [...tests.matchAll(/"([^"]+)"/g)].map((m) => `${m[1]}/`);
    })
    .sort();
}
// The modules of the Rust workspace of the client: the crates, with the Lisp of the Emacs app,
// whose tests the client job runs. `client` holds the files of the workspace itself (Cargo.lock,
// deny.toml, .cargo/) and the assets
const CLIENT_MODULES = [
  'client',
  'client/apps/emacs/outliner',
  'client/apps/emacs/outliner/lisp',
  'client/libs/client-api-embedded',
  'client/libs/client-api-http',
  'client/libs/client-cloud-sync',
  'client/libs/client-core',
  'client/libs/client-core-api',
  'client/libs/client-native-bridge',
  'client/libs/client-page-links',
  'client/libs/client-shell-embedded',
  'client/libs/client-shell-http',
  'client/libs/client-stickies',
  'client/libs/client-web-bridge',
  'client/tools/app-icon',
  'client/tools/shell-check',
];

// The coverage of the aarch64 Rust of Windows does not work: llvm-profdata takes no .profraw that
// it writes ("malformed instrumentation profile data: symbol name is empty", Rust 1.100.0, even for
// a crate of one function). The x86_64 Rust of the same version measures under emulation, so an
// ARM64 PC measures with it. A RUSTUP_TOOLCHAIN that is set already is kept
function covEnv() {
  if (process.platform !== 'win32' || arch() !== 'arm64' || process.env.RUSTUP_TOOLCHAIN) return undefined;
  const channel = readFileSync(join(ROOT, 'rust-toolchain.toml'), 'utf8').match(/^channel = "([^"]+)"/m)?.[1];
  if (!channel) throw new Error('rust-toolchain.toml has no channel');
  return { RUSTUP_TOOLCHAIN: `${channel}-x86_64-pc-windows-msvc` };
}

// `coverage` are more values of the coverage step: journal and client leave it to the CI.
// `lints` are arguments for clippy itself, after the ones for cargo
const rust = (args, coverage = {}, lints = '') => [
  { does: 'check', run: 'cargo fmt --check' },
  { does: 'check', run: `cargo clippy --all-targets ${args}${lints && ` -- ${lints}`}` },
  { does: 'test', run: `cargo test ${args}` },
  // Fails below 90% of the lines. The `cov` alias in .cargo/config.toml holds the crates and the floor
  { ...coverage, does: 'test', run: 'cargo cov --summary-only', env: covEnv() },
];
// The coverage step runs the tests once more, with the counting, in about 100 seconds here. The
// hook leaves it to the CI, which runs the job faster (the developer decided, 2026-11-29, #1343)
const COVERAGE_IN_CI = { ciOnly: true };

const emacs = '"$PETA_EMACS"';

// What a step does (`does`), as the hook tells it (#1648). Every step names one. The hook says that a
// job passed only when it ran a step that builds or tests the code of the job (`PASSES`). A step
// that only tests the scripts of the job (`tooling`), such as how coverage.mjs splits the shards,
// does not: on Linux, the hook ran only that step of outliner-android and called the job passed,
// while its Kotlin did not compile (#1646). scripts/verification.test.mjs guards both lists
export const KINDS = {
  prepare: '準備',
  check: '検査',
  build: 'ビルド',
  test: 'テスト',
  // Adds up what tests that ran before it counted, and compares it with the floor: it tests no code
  coverage: 'カバレッジの集計',
  tooling: '段の道具のテスト',
};
export const PASSES = ['build', 'test'];

// The counts of the kinds of the steps, in the order of KINDS, such as `準備1、テスト3`
function kindsOf(steps) {
  return Object.keys(KINDS)
    .map((kind) => [KINDS[kind], steps.filter((s) => s.does === kind).length])
    .filter(([, n]) => n > 0)
    .map(([label, n]) => `${label}${n}`)
    .join('、');
}

// The line of the hook for a job that did not fail, from what `runJob` gave: how many of its steps
// ran on this machine, of what kinds, and how many it left to the CI (#1648). A job passes only
// when a step that builds or tests its code ran (`PASSES`). The publish stages of other modules
// are counted apart, as they are not steps of the job
export function reportOf(name, { ran: everything, skipped }) {
  const ran = everything.filter((s) => !s.publish);
  const publishedHere = everything.filter((s) => s.publish);
  const own = skipped.filter((s) => !s.publish);
  const published = skipped.filter((s) => s.publish);
  const all = ran.length + own.length;
  const passed = ran.some((s) => PASSES.includes(s.does));
  // A job such as atlas-web only copies its files into its dist/: there is nothing to pass
  const nothingToPass = own.length === 0 && ran.length > 0 && ran.every((s) => s.does in KINDS && !PASSES.includes(s.does));
  const what = (steps) => (kindsOf(steps) === '' ? '' : `（${kindsOf(steps)}）`);
  const verdict = passed
    ? '通りました。'
    : nothingToPass
      ? 'ビルドとテストの段はありません。'
      : '通ったことにはなりません。ビルドとテストの段を、この機械では1つも回していません。';
  const parts = [`${name}: ${verdict}`];
  if (ran.length === 0) parts.push(`${all}段のどれも回していません。`);
  else if (own.length === 0) parts.push(`${all}段${what(ran)}をすべて回しました。`);
  else parts.push(`${all}段のうち${ran.length}段${what(ran)}を回しました。`);
  if (own.length > 0) parts.push(`残りの${own.length}段${what(own)}は、CIが回します。`);
  if (publishedHere.length > 0) parts.push(`ほかのモジュールの公開の段${publishedHere.length}段${what(publishedHere)}を回しました。`);
  if (published.length > 0) parts.push(`ほかのモジュールの公開の段${published.length}段${what(published)}も、CIが回します。`);
  return parts.join('');
}

export const JOBS = {
  // The settings of the checks themselves: the coverage floors, the files left out, the jobs of the
  // CI and the hook (scripts/verification.test.mjs). Any file can change them, and the run is short:
  // its module `.` holds every file, so any change but one in `NO_JOB` picks it (ADR 100 (4))
  guard: {
    dir: '.',
    modules: ['.'],
    steps: [{ does: 'test', run: 'node --test "scripts/*.test.mjs"' }],
  },
  journal: {
    dir: 'journal',
    // `journal` holds the files of the workspace itself (Cargo.lock, .cargo/, bench/, scripts/)
    modules: [
      'journal',
      'journal/hmtid',
      'journal/journal-api-types',
      'journal/journal-core',
      'journal/journal-names',
      'journal/journal-server',
      'journal/page-names',
      'journal/page-urls',
      'journal/property-names',
    ],
    steps: [
      // journal/clippy.toml disallows the methods that read the time of the system: the time comes
      // from the injected `Clock` (ADR 106, #1668). clippy only warns of them and passes, so the
      // lint is an error here
      ...rust('--workspace', COVERAGE_IN_CI, '-D clippy::disallowed_methods'),
      // The core also builds without the extensions, and then runs no script: a path that neither the
      // server nor the apps take (ADR 058, ADR 122)
      { does: 'test', run: 'cargo test -p journal-core --no-default-features' },
    ],
  },
  atlas: {
    dir: 'atlas',
    // The atlas job builds and tests atlas/web too
    modules: ['atlas', 'atlas/web'],
    // The crate measures the text with this font, built into it (src/measure.rs)
    uses: ['client/assets/NotoSansJP-Regular.ttf'],
    steps: [
      ...rust('--all-features'),
      // atlas.js is built from atlas.ts by tsc and committed (#1355). The build fails on a type
      // error, and a built atlas.js that differs from the committed one fails the diff: atlas.ts
      // was changed without building it, or atlas.js was changed by hand
      { does: 'prepare', cwd: 'atlas/web', run: 'npm ci' },
      { does: 'build', cwd: 'atlas/web', run: 'npm run build' },
      { does: 'check', run: 'git diff --exit-code -- web/atlas.js' },
      // The judgements of atlas.js that need no PixiJS, run in Node (atlas/web/atlas.test.mjs)
      { does: 'test', run: 'node --test "web/*.test.mjs"' },
    ],
  },
  // The canvas of the atlas publishes its declarations (atlas-api.d.ts, written by hand and held
  // with atlas.ts by the build of the atlas job) and its scripts (atlas.js, built and committed,
  // and pixi.min.js) in its dist/ (ADR 101). outliner-react reads them there (#1487, #1504). Node copies them, the same on every OS. No file picks it: the jobs that use it bring it
  'atlas-web': {
    dir: 'atlas/web',
    modules: [],
    steps: [
      { does: 'prepare', publish: true, run: `node -e "require('fs').rmSync('dist', { recursive: true, force: true })"` },
      { does: 'prepare', publish: true, run: `node -e "require('fs').cpSync('atlas-api.d.ts', 'dist/atlas-api.d.ts')"` },
      { does: 'prepare', publish: true, run: `node -e "require('fs').cpSync('atlas.js', 'dist/atlas.js')"` },
      { does: 'prepare', publish: true, run: `node -e "require('fs').cpSync('pixi.min.js', 'dist/pixi.min.js')"` },
    ],
  },
  client: {
    dir: 'client',
    modules: CLIENT_MODULES,
    // Not for the runtime, but kept (ADR 100 leaves the tests out of `uses`, #1489): the tests of
    // shell-check (`cargo test --workspace`) read the sources of the native shells (S2, the common
    // tests) and of journal-server (S1). The web shell runs them in its own job (#1365). They also
    // check the time waits of the screen tests of every shell, the e2e tests of the web shell too
    uses: ['client/apps/native-app/', 'journal/journal-server/', ...screenTests()],
    steps: [
      ...rust('--workspace', COVERAGE_IN_CI),
      // The bridges reach client-core only through client-core-api: deny.toml lets no other crate
      // depend on it directly (ADR 095). The licenses and the advisories come in #1391
      { does: 'check', run: 'cargo deny check bans' },
      // What only a native shell needs is behind features: the generation of its types, the
      // examples of the values of its border, and the entrance for another language
      { does: 'check',
        run: 'cargo clippy -p client-native-bridge -p client-shell-http --features client-native-bridge/facet_typegen,client-shell-http/ffi --all-targets',
      },
      { does: 'test',
        run: 'cargo test -p client-native-bridge -p client-shell-http --features client-native-bridge/facet_typegen,client-shell-http/ffi --test codegen --test border_examples --test ffi',
      },
      // The browser side of client-web-bridge (src/web.rs) is built for wasm only
      { does: 'check', run: 'cargo clippy --target wasm32-unknown-unknown -p client-web-bridge --lib' },
      // The Emacs mode. These tests need no process. The E2E tests are in the emacs-e2e job
      { does: 'test',
        cwd: 'client/apps/emacs/outliner',
        needs: ['PETA_EMACS'],
        run: `${emacs} -Q --batch -L lisp -l lisp/test/peta-journal-test.el -f ert-run-tests-batch-and-exit`,
      },
      { does: 'check',
        cwd: 'client/apps/emacs/outliner',
        needs: ['PETA_EMACS', 'ELISP_FORMATTER'],
        run: `${emacs} -Q --batch -l "$ELISP_FORMATTER" -f elisp-formatter-check lisp`,
      },
    ],
  },
  // The shell of Emacs publishes its program in its dist/bin (ADR 101): cargo install builds it
  // from this folder, with the .exe on Windows. The Lisp app and the E2E tests read it there
  // (#1488). Its code is checked by the client job. No file picks it: the jobs that use it bring it
  'outliner-emacs': {
    dir: 'client/apps/emacs/outliner',
    modules: [],
    steps: [
      { does: 'prepare', publish: true, run: `node -e "require('fs').rmSync('dist', { recursive: true, force: true })"` },
      { does: 'build', publish: true, run: 'cargo install --locked --path . --root dist' },
    ],
  },
  // The E2E tests of the Emacs mode press real keys, with the real shell and a real server. The
  // shell comes from the dist/ of outliner-emacs (#1488)
  'emacs-e2e': {
    dir: '.',
    modules: ['client/apps/emacs/outliner/lisp'],
    // The shell has no border files: its folder stands for them. The tests talk to a real server
    uses: ['client/apps/emacs/outliner/', ...REST_API],
    steps: [
      { does: 'prepare', cwd: 'journal', run: 'cargo build -p journal-server' },
      // The tests skip themselves when a program is missing, and the job would pass with no test run
      {
        does: 'test',
        cwd: 'client/apps/emacs/outliner',
        needs: ['PETA_EMACS'],
        programs: [`journal/target/debug/journal-server${EXE}`, `client/apps/emacs/outliner/dist/bin/outliner-emacs${EXE}`],
        env: { PETA_E2E_SERVER: join(ROOT, 'journal', 'target', 'debug', `journal-server${EXE}`) },
        run: `${emacs} -Q --batch -L lisp -L lisp/test -l lisp/test/peta-journal-e2e.el -f ert-run-tests-batch-and-exit`,
      },
      // Runs the tests of the buffer and the E2E tests once more in one Emacs, and fails below 90%
      // of the lines of the Lisp covered (coverage.mjs, which reads PETA_EMACS). Why once more: the
      // measurement changes the code that runs, and the steps before this one test it as it is.
      // The hook leaves it to the CI, as it runs the same tests again (the developer decided,
      // 2026-11-29, #1343)
      {
        does: 'test',
        ciOnly: true,
        cwd: 'client/apps/emacs/outliner',
        programs: [`journal/target/debug/journal-server${EXE}`, `client/apps/emacs/outliner/dist/bin/outliner-emacs${EXE}`],
        env: { PETA_E2E_SERVER: join(ROOT, 'journal', 'target', 'debug', `journal-server${EXE}`) },
        run: 'node coverage.mjs',
      },
    ],
  },
  todo: {
    dir: 'client/apps/web-app/todo',
    modules: ['client/apps/web-app/todo'],
    steps: [
      { does: 'prepare', run: 'npm ci' },
      { does: 'check', run: 'npm run format:check' },
      { does: 'check', run: 'npm run lint' },
      // Runs the tests, and fails below 90% of the lines covered (vitest.config.ts)
      { does: 'test', run: 'npm run coverage' },
      { does: 'build', run: 'npm run build' },
    ],
  },
  // The bridge of the web shell publishes the core as wasm and the TypeScript types of the border
  // in its dist/ (ADR 101). Its code is checked by the client job. No file picks it: the jobs that
  // use it bring it (`uses`)
  'client-web-bridge': {
    dir: 'client/libs/client-web-bridge',
    modules: [],
    steps: [
      { does: 'build', publish: true, run: 'wasm-pack build . --target web --release --out-dir dist/wasm --out-name bridge --no-pack' },
      { does: 'build', publish: true, run: 'cargo run -q -p client-web-bridge --bin web-codegen -- dist/border' },
    ],
  },
  // The web shell in React. Its core is the wasm of client-web-bridge. The tests, the lint and the
  // types need that wasm and the types of the border, which `npm run border` copies from the dist/
  // of client-web-bridge, with the declarations of the canvas of the atlas from the dist/ of
  // atlas/web. The e2e tests with Playwright are in the outliner-react-e2e job.
  'outliner-react': {
    dir: 'client/apps/web-app/outliner-react',
    // prettier checks the files of the e2e tests too
    modules: ['client/apps/web-app/outliner-react', 'client/apps/web-app/outliner-react/e2e'],
    // The bridge has no border files committed yet (#1485): its folder stands for them. The
    // declarations and the scripts of the canvas of the atlas come from the dist/ of atlas/web
    // (#1487, #1504). shell-check, which the first steps run, and the examples of the common tests
    // are kept too, as they picked this job before #1489
    uses: [
      'atlas/web/atlas-api.d.ts',
      'atlas/web/atlas.js',
      'atlas/web/pixi.min.js',
      'client/libs/client-web-bridge/',
      'client/tools/shell-check/',
    ],
    steps: [
      // S2 of shell-check (ADR 064). The client job runs it for every shell in its `cargo test`, but
      // a change to this shell alone does not pick the client job (#1365)
      { does: 'check', cwd: 'client', run: 'cargo run -q -p shell-check -- s2 outliner-react' },
      // The check of the common tests (ADR 089), for the same reason (#1371)
      { does: 'check', cwd: 'client', run: 'cargo run -q -p shell-check -- common outliner-react' },
      { does: 'prepare', run: 'npm ci' },
      { does: 'prepare', run: 'npm run border' },
      { does: 'check', run: 'npm run format:check' },
      { does: 'check', run: 'npm run lint' },
      // Runs the tests, and fails below 90% of the lines covered (vitest.config.ts)
      { does: 'test', run: 'npm run coverage' },
      // `--ignore-scripts`: the step above built the border, and `prebuild` would build it again
      { does: 'build', run: 'npm run build --ignore-scripts' },
    ],
  },
  // The e2e tests of the web shell. Playwright drives the built shell in a browser without a window,
  // against a real journal server that it starts on a port of its own, with all its files in a
  // temporary folder (e2e/playwright.config.ts). The template extension is copied into that server.
  // The hook leaves every step to the CI, and says so: the job takes about 400 seconds here, and
  // the CI runs it faster, at the same time as the other jobs (the developer decided, 2026-11-29,
  // #1343). Run it by hand before the CI does with: node scripts/checks.mjs run outliner-react-e2e
  'outliner-react-e2e': {
    dir: 'client/apps/web-app/outliner-react/e2e',
    // The tests build and run the shell
    modules: ['client/apps/web-app/outliner-react/e2e', 'client/apps/web-app/outliner-react'],
    // The build of the shell that Playwright starts reads the dist/ of the bridge and of atlas/web.
    // The tests talk to a real server, with the template extension copied into it
    uses: [
      'atlas/web/atlas-api.d.ts',
      'atlas/web/atlas.js',
      'atlas/web/pixi.min.js',
      'client/libs/client-web-bridge/',
      'ext-functions/auto-template/',
      ...REST_API,
    ],
    steps: [
      // Playwright builds the server too, but gives the server and the shell 15 minutes together
      // to come up. A first build of the server alone can take longer
      { does: 'prepare', ciOnly: true, cwd: 'journal', run: 'cargo build --release' },
      // The build of the shell that Playwright starts needs its packages
      { does: 'prepare', ciOnly: true, cwd: 'client/apps/web-app/outliner-react', run: 'npm ci' },
      { does: 'prepare', ciOnly: true, run: 'npm ci' },
      // The browser of the version of Playwright in package-lock.json. It is downloaded once
      { does: 'prepare', ciOnly: true, run: 'npx playwright install chromium' },
      { does: 'test', ciOnly: true, run: 'npm run e2e' },
      // What the e2e tests counted of atlas.js in Chromium, under 90% of its lines fails (#1310)
      { does: 'coverage', ciOnly: true, run: 'node atlas-coverage.mjs' },
    ],
  },
  'memoview-win': {
    dir: 'client/apps/webview-app/memoview-win',
    // `memoview-win` holds the files of both projects (Directory.Build.props, dotnet-tools.json)
    modules: [
      'client/apps/webview-app/memoview-win',
      'client/apps/webview-app/memoview-win/memoview',
      'client/apps/webview-app/memoview-win/memoview-tests',
    ],
    steps: [
      // CSharpier is a local tool of memoview-win (dotnet-tools.json)
      { does: 'prepare', run: 'dotnet tool restore' },
      { does: 'check', run: 'dotnet csharpier check .' },
      // Runs the tests, and fails below 90% of the lines covered (the Coverage target of
      // MemoView.Tests.csproj). Why in this folder: its global.json selects the test runner, and
      // the SDK finds it only from the current folder upward. The analyzers run in both builds
      { does: 'test', cwd: 'client/apps/webview-app/memoview-win/memoview-tests', run: 'dotnet build -t:Coverage' },
      // The tests compile only the files without WinUI. The build shows what breaks in the rest.
      // WinUI builds only on Windows, with the MSBuild of Visual Studio
      { does: 'build',
        os: 'win32',
        needs: ['MSBUILD'],
        run: '"$MSBUILD" memoview/MemoView.csproj -restore -p:Platform=x64 -nologo -v:m',
      },
    ],
  },
  // The bridge of the Windows shell publishes the C# types of the border (csharp/PetaTypes.csproj)
  // in its dist/csharp (ADR 101). stickies-win reads them there. Only the Windows shell uses it,
  // and the hook on Windows runs it as it ran generate.ps1, which made the same before (#1497).
  // cmd.exe has no `rm -rf`, so PowerShell removes the old folder. No file picks it: the jobs that
  // use it bring it
  'client-native-bridge-csharp': {
    dir: 'client/libs/client-native-bridge',
    publishes: 'dist/csharp',
    modules: [],
    steps: [
      { does: 'prepare',
        publish: true,
        os: 'win32',
        run: 'pwsh -NoProfile -Command "if (Test-Path dist/csharp) { Remove-Item dist/csharp -Recurse -Force }"',
      },
      { does: 'build',
        publish: true,
        os: 'win32',
        run: 'cargo run -q -p client-native-bridge --features facet_typegen --bin codegen -- csharp dist/csharp',
      },
    ],
  },
  // The core of stickies-win: BoltFFI packs it for win-x64, with the C# that calls it (PetaCore)
  // and its NuGet package, into its dist/csharp (ADR 101). pack-csharp.ps1 picks the x64 Rust on
  // an ARM64 PC. No file picks it: the jobs that use it bring it
  'client-shell-http-csharp': {
    dir: 'client/libs/client-shell-http',
    publishes: 'dist/csharp',
    modules: [],
    steps: [{ does: 'build', publish: true, os: 'win32', run: 'pwsh -NoProfile -File pack-csharp.ps1' }],
  },
  // The sticky notes on Windows. PetaBorder, the C# side of the border, is tested without WinUI.
  // The tests of the windows (PetaScreens.Tests) press real keys. They run in the coverage step,
  // on the Windows runner of the CI too. Every step is for Windows. PetaBorder and its tests could
  // run on a Mac, but the developer decided not to run them there (#1085): the app runs on Windows
  // only.
  'stickies-win': {
    dir: 'client/apps/native-app/stickies-win',
    modules: [
      'client/apps/native-app/stickies-win',
      'client/apps/native-app/stickies-win/PetaBorder',
      'client/apps/native-app/stickies-win/PetaBorder.Tests',
      'client/apps/native-app/stickies-win/PetaScreens',
      'client/apps/native-app/stickies-win/PetaScreens.Tests',
      'client/apps/native-app/stickies-win/PetaStickies',
    ],
    // Some tests of PetaBorder talk to a real server
    uses: [
      'client/libs/client-native-bridge/dist/csharp/',
      'client/libs/client-shell-http/dist/csharp/',
      COMMON_TESTS,
      ...REST_API,
    ],
    steps: [
      // generated/: the C# types of the border and the core as a library, copied from the dist/
      // of client-native-bridge and of client-shell-http
      { does: 'prepare', os: 'win32', run: 'pwsh -NoProfile -File generate.ps1' },
      // Some tests of PetaBorder talk to a real journal server
      { does: 'prepare', os: 'win32', cwd: 'journal', run: 'cargo build -p journal-server' },
      // CSharpier is a local tool of stickies-win (dotnet-tools.json)
      { does: 'prepare', os: 'win32', run: 'dotnet tool restore' },
      { does: 'check', os: 'win32', run: 'dotnet csharpier check .' },
      // Runs the tests, and fails below 90% of the lines covered (the Coverage target of
      // PetaBorder.Tests.csproj). The analyzers run in the build. The tests of the windows press
      // real keys, so the hook leaves this step to the CI (ADR 086)
      {
        does: 'test',
        os: 'win32',
        screen: true,
        cwd: 'client/apps/native-app/stickies-win/PetaBorder.Tests',
        programs: [`journal/target/debug/journal-server${EXE}`],
        env: { PETA_E2E_SERVER: join(ROOT, 'journal', 'target', 'debug', `journal-server${EXE}`) },
        run: 'dotnet build -t:Coverage',
      },
      // The app itself. Its entry point is left out of the coverage, and no test builds it, so
      // only this step shows what breaks in it. WinUI builds only on Windows
      { does: 'build', os: 'win32', run: 'dotnet build PetaStickies -nologo -v:q' },
    ],
  },
  // The bridge of the Apple shells publishes the Swift types of the border (PetaTypes) in its
  // dist/apple (ADR 101). stickies-mac, outliner-ios and swift-shared read them there. The step
  // needs no Mac, but only the Apple shells use it, and the hook on a Mac runs it as it ran
  // generate.sh, which made the same before (#1496). No file picks it: the jobs that use it bring it
  'client-native-bridge-apple': {
    dir: 'client/libs/client-native-bridge',
    publishes: 'dist/apple',
    modules: [],
    steps: [
      { does: 'prepare', publish: true, os: 'darwin', run: 'rm -rf dist/apple' },
      { does: 'build',
        publish: true,
        os: 'darwin',
        run: 'cargo run -q -p client-native-bridge --features facet_typegen --bin codegen -- swift dist/apple',
      },
    ],
  },
  // The core of stickies-mac: BoltFFI packs it as an xcframework for the Mac, with the Swift that
  // calls it (PetaCore), into its dist/apple (ADR 101). No file picks it: the jobs that use it bring it
  'client-shell-http-apple': {
    dir: 'client/libs/client-shell-http',
    publishes: 'dist/apple',
    modules: [],
    steps: [
      { does: 'prepare', publish: true, os: 'darwin', run: 'rm -rf dist/apple' },
      { does: 'build', publish: true, os: 'darwin', run: 'boltffi pack apple --release' },
    ],
  },
  // The sticky notes on macOS, in SwiftUI. Everything here needs Xcode, so every step is for macOS:
  // elsewhere the hook skips them and says so. The tests that put the views in windows run here too
  'stickies-mac': {
    dir: 'client/apps/native-app/stickies-mac',
    // `native-app` holds swift-format.sh, which checks the Swift of both Apple shells
    modules: ['client/apps/native-app', 'client/apps/native-app/stickies-mac', 'client/apps/native-app/swift-shared'],
    // coverage.sh builds journal-server: most of the tests talk to it
    uses: [
      'client/libs/client-native-bridge/dist/apple/',
      'client/libs/client-shell-http/dist/apple/',
      COMMON_TESTS,
      ...REST_API,
    ],
    steps: [
      // generated/: the core as a library, copied from the dist/ of client-shell-http. The types of
      // the border are read from the dist/ of client-native-bridge
      { does: 'prepare', os: 'darwin', run: './generate.sh' },
      // swift-format checks the Swift of both Apple shells and of swift-shared at once
      { does: 'check', os: 'darwin', cwd: 'client/apps/native-app', run: './swift-format.sh --check' },
      // Builds journal-server, runs the tests, and fails below 90% of the lines covered. The files
      // left out are in the comment of coverage.sh
      { does: 'test', os: 'darwin', run: './coverage.sh' },
      // The tests of swift-shared, among them the common tests (ADR 089). `swift test` here does
      // not run the tests of a package it depends on
      { does: 'test', os: 'darwin', cwd: 'client/apps/native-app/swift-shared', run: 'swift test' },
    ],
  },
  // The outliner on iOS, in SwiftUI. Everything here needs Xcode and the simulator of an iPhone, so
  // every step is for macOS. The tests of the packages, of the app and of the screen all run in the
  // simulator, in the coverage step.
  // The core with the journal inside, for iOS: BoltFFI packs it as an xcframework for a device,
  // the simulator and the Mac, with the Swift that calls it (PetaCore), into its dist/apple (ADR
  // 101). Only outliner-ios uses it, and brings it
  'client-shell-embedded-apple': {
    dir: 'client/libs/client-shell-embedded',
    publishes: 'dist/apple',
    modules: [],
    steps: [
      { does: 'prepare', publish: true, os: 'darwin', run: 'rm -rf dist/apple' },
      { does: 'build', publish: true, os: 'darwin', run: './pack-apple.sh' },
      // The tests of journal-core on file names spelled another way. The disk of a Mac takes
      // `notes.md` and `Notes.md` for one name, as Windows does; the journal job runs on Linux
      // only, where they are two names. This job runs on macOS whenever journal-core changes
      // (#1658; the developer decided, 2026-12-11)
      {
        does: 'test',
        os: 'darwin',
        cwd: 'journal',
        run: 'cargo test -p journal-core --lib path_mapper && cargo test -p journal-core --test it spelling_on_disk',
      },
    ],
  },
  // It was beta (ADR 092) until ADR 100 made a job stop a pull request only when what it depends
  // on changes, and every job run on main (#1481)
  'outliner-ios': {
    dir: 'client/apps/native-app/outliner-ios',
    // The CI runs the tests in shards, a job for each, on what this job built, and adds up the
    // coverage of them all in one more job (#1524)
    then: ['outliner-ios-shard', 'outliner-ios-coverage'],
    modules: ['client/apps/native-app', 'client/apps/native-app/outliner-ios', 'client/apps/native-app/swift-shared'],
    uses: ['client/libs/client-native-bridge/dist/apple/', 'client/libs/client-shell-embedded/dist/apple/', COMMON_TESTS],
    steps: [
      // generated/: the core as a library for the phone, the simulator and the Mac, copied from
      // the dist/ of client-shell-embedded. The types of the border are read from the dist/ of
      // client-native-bridge
      { does: 'prepare', os: 'darwin', run: './generate.sh' },
      // swift-format checks the Swift of both Apple shells and of swift-shared at once
      { does: 'check', os: 'darwin', cwd: 'client/apps/native-app', run: './swift-format.sh --check' },
      // How shards.mjs splits the tests and checks the shards. It needs no simulator, and takes
      // a second, so it runs on any machine
      { does: 'tooling', run: 'node --test shards.test.mjs' },
      // The first step of the coverage: the app and its tests, built once with the counting of
      // the lines. The two jobs below go on with what it built
      { does: 'build', os: 'darwin', run: './coverage.sh build' },
      // The tests of swift-shared, among them the common tests (ADR 089). The scheme of the app
      // does not run them; they need no simulator
      { does: 'test', os: 'darwin', cwd: 'client/apps/native-app/swift-shared', run: 'swift test' },
    ],
  },
  // The tests in the simulator. In the CI, each job of a matrix runs one shard of them
  // (PETA_IOS_SHARD of PETA_IOS_SHARDS). A test that fails runs once more, in its shard. By hand,
  // each shard runs as a stage of its own, in the same split: `run outliner-ios-shard --shard <i>`
  // after `run outliner-ios --alone`, and `run outliner-ios-coverage` at the end (#1558)
  'outliner-ios-shard': {
    dir: 'client/apps/native-app/outliner-ios',
    shards: { count: 5, index: 'PETA_IOS_SHARD', of: 'PETA_IOS_SHARDS' },
    // The hook leaves the tests in the simulator to the CI: in one stage, they take 15 to 20
    // minutes on the machine of the developer (the developer decided, 2026-12-04, #1586). Run by
    // hand, the job runs them
    steps: [{ does: 'test', os: 'darwin', ciOnly: true, run: './coverage.sh shard' }],
  },
  // Checks that the shards ran each test once, merges what they counted, and fails below 90% of
  // the lines covered. The files left out are in the comment of coverage.sh
  'outliner-ios-coverage': {
    dir: 'client/apps/native-app/outliner-ios',
    steps: [{ does: 'coverage', os: 'darwin', ciOnly: true, run: './coverage.sh report' }],
  },
  // The outliner on Android, in Kotlin with Compose. The steps are shell scripts, so they are for
  // Linux, the OS of its runner in the CI. They need ANDROID_HOME, a JDK 21 and BoltFFI (README.md
  // of the module). The hook leaves them to the CI, all but the test of coverage.mjs, and says
  // so: the CI runs the job in about 12 minutes (#1333), faster than the machine of the developer
  // (the developer decided, 2026-11-29, #1342). Run by hand, the job runs them all
  // The bridge of the Android shell publishes the Kotlin of the border in its dist/android (ADR
  // 101). The hook leaves it to the CI, with the core below, as it left generate.sh of
  // outliner-android (#1342). Its code is checked by the client job. No file picks it: the jobs
  // that use it bring it (`uses`)
  'client-native-bridge-android': {
    dir: 'client/libs/client-native-bridge',
    publishes: 'dist/android',
    modules: [],
    steps: [
      { does: 'prepare', publish: true, os: 'linux', ciOnly: true, run: 'rm -rf dist/android' },
      { does: 'build',
        publish: true,
        os: 'linux',
        ciOnly: true,
        run: 'cargo run -q -p client-native-bridge --features facet_typegen --bin codegen -- kotlin dist/android',
      },
    ],
  },
  // The core with the journal inside, for Android: BoltFFI packs the class that calls it and the
  // core as a library for each kind of device into its dist/android (ADR 101). It needs the
  // Android NDK, and builds each kind for minutes, so the hook leaves it to the CI.
  // PETA_ANDROID_ABIS builds only the kinds it names. No file picks it: the jobs that use it bring
  // it (`uses`)
  'client-shell-embedded-android': {
    dir: 'client/libs/client-shell-embedded',
    publishes: 'dist/android',
    modules: [],
    steps: [
      { does: 'prepare', publish: true, os: 'linux', ciOnly: true, run: 'rm -rf dist/android' },
      { does: 'build', publish: true, os: 'linux', ciOnly: true, needs: ['ANDROID_NDK_HOME'], run: './pack-android.sh' },
    ],
  },
  'outliner-android': {
    dir: 'client/apps/native-app/outliner-android',
    // The CI runs the tests on the device in shards, a job for each, and adds up the coverage of
    // them all in one more job (#1333)
    then: ['outliner-android-device', 'outliner-android-coverage'],
    modules: ['client/apps/native-app/outliner-android', 'client/apps/native-app/outliner-android/app'],
    uses: [
      'client/libs/client-native-bridge/dist/android/',
      'client/libs/client-shell-embedded/dist/android/',
      COMMON_TESTS,
    ],
    steps: [
      // generated/: the Kotlin of the border and the core as a library for each kind of device,
      // copied from the dist/ of client-native-bridge and of client-shell-embedded
      { does: 'prepare', os: 'linux', ciOnly: true, run: './generate.sh' },
      { does: 'check', os: 'linux', ciOnly: true, run: './gradlew ktfmtCheck' },
      // How coverage.mjs reads the test runner and checks the shards. It needs no device, and
      // takes a few seconds, so the hook runs it too
      { does: 'tooling', run: 'node --test coverage.test.mjs' },
      // The first step of the coverage (coverage.mjs): the tests of the JVM, among them the common
      // tests (ADR 089), and the app and the tests of the screen built with the counting of the
      // lines. The two jobs below go on with what it built. The hook leaves the coverage to the
      // CI, for the emulator is heavy (#1205)
      { does: 'test', os: 'linux', ciOnly: true, run: 'node coverage.mjs build' },
    ],
  },
  // The tests of the screen, in an emulator without a window. In the CI, each job of a matrix runs
  // one shard of them (PETA_ANDROID_SHARD of PETA_ANDROID_SHARDS). A test that fails runs once
  // more, in its shard
  'outliner-android-device': {
    dir: 'client/apps/native-app/outliner-android',
    steps: [{ does: 'test', os: 'linux', ciOnly: true, run: 'node coverage.mjs device' }],
  },
  // Checks that the shards ran each test once, adds up the counts of the lines of all the tests,
  // and fails below 90% of the lines covered (the coverage task of app/build.gradle.kts)
  'outliner-android-coverage': {
    dir: 'client/apps/native-app/outliner-android',
    steps: [{ does: 'coverage', os: 'linux', ciOnly: true, run: 'node coverage.mjs report' }],
  },
};

// The jobs that go on with the checks of another (`then`): only that job picks them
const PARTS = new Set(Object.values(JOBS).flatMap((job) => job.then ?? []));

// Whether a path is the folder or the file `at`, or in it. `.` holds every path
const within = (path, at) => {
  const folder = at.replace(/\/$/, '');
  return folder === '.' || path === folder || path.startsWith(`${folder}/`);
};

// The module of a path: the deepest folder of the `modules` of the jobs that holds it (ADR 100). A
// path in none of them, such as README.md, is in no module. `.` of the guard is no module here
export function moduleOf(path) {
  const folders = new Set(Object.values(JOBS).flatMap((job) => job.modules ?? []));
  folders.delete('.');
  return [...folders].filter((folder) => within(path, folder)).sort((a, b) => b.length - a.length)[0];
}

// The folder of each Rust crate of the modules of the jobs, with the folders of the crates that it
// depends on through a path, and their own, from `cargo metadata` (ADR 100 (2)). Every kind of
// dependency counts, [dev-dependencies] too: a test of a crate breaks when one of them changes,
// and the selection before #1489 picked the job for them. Read once in this process
let crateFolders;
function pathDependencies() {
  if (crateFolders) return crateFolders;
  const direct = {};
  const folders = [...new Set(Object.values(JOBS).flatMap((job) => job.modules ?? []))].filter((m) => existsSync(join(ROOT, m, 'Cargo.toml')));
  const relative = (path) => path.slice(ROOT.length + 1).replaceAll('\\', '/');
  for (const folder of folders) {
    if (direct[folder]) continue;
    const metadata = JSON.parse(
      execFileSync('cargo', ['metadata', '--no-deps', '--format-version', '1', '--manifest-path', join(ROOT, folder, 'Cargo.toml')], {
        cwd: ROOT,
        encoding: 'utf8',
        maxBuffer: 64 * 1024 * 1024,
      }),
    );
    for (const pkg of metadata.packages) {
      const at = relative(resolve(pkg.manifest_path, '..'));
      direct[at] = pkg.dependencies.filter((d) => d.path).map((d) => relative(resolve(d.path)));
    }
  }
  crateFolders = {};
  for (const folder of Object.keys(direct)) {
    const seen = new Set();
    const walk = (f) => {
      for (const d of direct[f] ?? []) {
        if (!seen.has(d)) {
          seen.add(d);
          walk(d);
        }
      }
    };
    walk(folder);
    crateFolders[folder] = [...seen];
  }
  return crateFolders;
}

// The bridges whose border files are not committed yet (ADR 100 (1), #1485): a job that uses one is
// picked also by a change to a crate that the bridge depends on through a path (`selects`)
const UNCOMMITTED_BORDERS = [
  'client/libs/client-native-bridge',
  'client/libs/client-shell-embedded',
  'client/libs/client-shell-http',
  'client/libs/client-web-bridge',
];

// What a job depends on, by the folders of the crates that its Rust modules depend on through a path
function cratesOf(name) {
  const deps = pathDependencies();
  return [...new Set((JOBS[name].modules ?? []).flatMap((m) => deps[m] ?? []))];
}

// Whether a change to the file picks the job on a pull request (ADR 100 (3)): the file is what every
// job depends on, or in a module of the job, or in its `uses`, or in a crate that its crates depend
// on through a path. A file in the dist/ of a module is not committed, and the border files of most
// bridges are not committed yet (#1485): such a file of `uses` stands for its whole module
export function selects(name, file) {
  const { modules = [], uses = [] } = JOBS[name];
  if (EVERY_JOB.some((g) => within(file, g))) return true;
  if (modules.includes('.')) return true;
  const module = moduleOf(file);
  if (module !== undefined && modules.includes(module)) return true;
  for (const use of uses) {
    const dist = use.match(/^(.*?)\/dist(\/|$)/);
    if (dist ? module === dist[1] : within(file, use)) return true;
    // Until the border files of the bridge are committed and compared (ADR 100 (1)), nothing shows
    // that a change to a crate it depends on left its API as it was: such a change picks the job
    // too. The border of the Emacs shell (peta-journal-protocol.el) is committed and compared
    const bridge = dist ? dist[1] : use.replace(/\/$/, '');
    if (UNCOMMITTED_BORDERS.includes(bridge) && module !== undefined && (pathDependencies()[bridge] ?? []).includes(module)) return true;
  }
  return module !== undefined && cratesOf(name).some((crate) => module === crate);
}

// The jobs that the changed files touch. Every kind of file counts, Markdown too: a test can read
// a Markdown file as its data, and the name of a file does not tell which ones it reads. Only the
// files under docs/ touch no job, as the developer decided: no check reads them. Nor do the files
// of tools/sync-probe and tools/sync-model: ADR 114 and ADR 116 were rejected, and their code stays
// on main only to be read. No job checks them; they are run by hand with `cargo test` and
// `cargo cov` in their folders (the developer decided, 2026-12-07)
const NO_JOB = ['docs/', 'tools/sync-probe/', 'tools/sync-model/'];
function touchedJobs(files) {
  const checked = files.filter((f) => !NO_JOB.some((folder) => f.startsWith(folder)));
  return Object.keys(JOBS).filter((name) => !PARTS.has(name) && checked.some((f) => selects(name, f)));
}

// The jobs that the hook and the CI run for the changed files. A beta job is never one of them,
// whatever files changed (ADR 092)
export function jobsFor(files) {
  const picked = touchedJobs(files).filter((name) => !JOBS[name].beta);
  const publishers = new Set(picked.flatMap(publishersOf));
  return Object.keys(JOBS).filter((name) => picked.includes(name) || publishers.has(name));
}

// The files that the plan job of the CI counts, to pick the jobs (ADR 100). A pull request counts
// the files it changed itself. A push to main and a run by hand count every file, and so pick every
// job.
//
// For a pull request, actions/checkout checks out refs/pull/N/merge: the head of the pull request
// merged into main as it is now. Its first parent is that main, and its second the head. The list
// joins two diffs, as neither holds the other:
// - from where the head left that main (`main...head`, as GitHub shows the changed files and as the
//   hook counts them): also a file that main got in the same form in another commit;
// - from that main to the merge (`main HEAD`): also a file that the three-dot diff drops when there
//   are two merge bases (criss-cross), and git takes one of them.
// Neither holds what main got after the pull request was opened. Not the base.sha of the event: it
// stays where main was then, and the diff from it also held what main got after (#1739). When HEAD
// is not that merge (a merge of another head, or no merge at all), what the pull request changed is
// not known: every file counts, so that the plan runs more jobs, never fewer. A failure of git (no
// merge base, in a shallow clone) throws, and the plan fails
export function changedFiles(event, head, root = ROOT) {
  const git = (...args) => execFileSync('git', args, { cwd: root, encoding: 'utf8' }).split('\n').filter(Boolean);
  if (event === 'pull_request') {
    const [, main, merged] = git('rev-list', '--parents', '-n', '1', 'HEAD')[0].split(' ');
    if (head && merged === head) {
      const files = [...git('diff', '--name-only', `${main}...${merged}`), ...git('diff', '--name-only', main, 'HEAD')];
      return [...new Set(files)].sort();
    }
  }
  return git('ls-files');
}

// The jobs whose publish stages (`publish: true`) make the dist/ that a job needs: those of the
// modules that hold a file of its `uses` (ADR 101). A module with a publish job for each platform
// names in `publishes` the folder that each writes: only a file in that folder brings the job
export function publishersOf(name) {
  const uses = JOBS[name].uses ?? [];
  return Object.keys(JOBS).filter((other) => {
    const { dir, publishes, steps } = JOBS[other];
    const folder = publishes === undefined ? `${dir}/` : `${dir}/${publishes}/`;
    return other !== name && steps.some((s) => s.publish) && uses.some((u) => u.startsWith(folder));
  });
}

// The publish stages that ran in this process: each runs once, however many jobs use it
const PUBLISHED = new Set();

// The beta jobs that the changed files touch, and that `jobsFor` left out. The hook and the CI
// name them, so that nobody takes their silence for a pass
export function betaLeftOut(files) {
  return touchedJobs(files).filter((name) => JOBS[name].beta);
}

// The MSBuild of Visual Studio is not on the PATH of a developer's machine. vswhere finds it
function findMsbuild() {
  if (process.env.MSBUILD) return process.env.MSBUILD;
  const onPath = spawnSync('msbuild -version', { stdio: 'ignore', shell: true });
  if (onPath.status === 0) return 'msbuild';
  const vswhere = 'C:/Program Files (x86)/Microsoft Visual Studio/Installer/vswhere.exe';
  if (process.platform !== 'win32' || !existsSync(vswhere)) return undefined;
  const found = spawnSync(vswhere, ['-latest', '-requires', 'Microsoft.Component.MSBuild', '-find', 'MSBuild\\**\\Bin\\MSBuild.exe'], {
    encoding: 'utf8',
  });
  return found.stdout.split(/\r?\n/).find((l) => l.trim())?.trim();
}

// The command of a step on an OS, or undefined when the step is for another OS
export function commandOf(step, platform = process.platform) {
  return step.os && step.os !== platform ? undefined : step.run;
}

// Why a step is for another OS, or undefined when it is for this one
function otherOs(step) {
  return commandOf(step) === undefined ? `${step.os}でしか動かない` : undefined;
}

// The other machine that runs the steps for its OS, for a checkout at `root`: the Mac of the
// developer, on another OS than macOS. Undefined when there is none
export function remoteFor(root = ROOT) {
  return process.platform === 'darwin' ? undefined : macOf(root);
}

// The log that the hook before a pull request writes for the commit at HEAD of `root`. The
// marks of the jobs that passed are in the same folder. The AI prints this path before the hook
// runs, so that the developer can watch the log
export function logFileFor(root = ROOT) {
  const git = (...args) => execFileSync('git', args, { cwd: root, encoding: 'utf8' }).trim();
  return join(resolve(root, git('rev-parse', '--git-common-dir')), 'peta-verify', `${git('rev-parse', 'HEAD')}.log`);
}

// Runs a command in the shell of this OS. `log` gets the output as it comes. Resolves to
// { status, out }, with all of the output
export function runCommand(command, { cwd, env, log }) {
  // The shell is called by hand: `shell: true` warns that the command is not escaped (DEP0190)
  const [shell, args] =
    process.platform === 'win32'
      ? [env.ComSpec ?? 'cmd.exe', ['/d', '/s', '/c', `"${command}"`]]
      : ['/bin/sh', ['-c', command]];
  return streamed(shell, args, { cwd, env, windowsVerbatimArguments: process.platform === 'win32' }, log);
}

// Runs a program, and hands its output to `log` as it comes. Resolves to { status, out }
export function streamed(program, args, options, log) {
  return new Promise((done) => {
    let out = '';
    const child = spawn(program, args, { ...options, stdio: ['ignore', 'pipe', 'pipe'] });
    const take = (chunk) => {
      out += chunk;
      log(chunk);
    };
    // The decoder of a stream keeps a letter whole when its bytes come in two chunks
    child.stdout.setEncoding('utf8').on('data', take);
    child.stderr.setEncoding('utf8').on('data', take);
    child.on('error', (e) => take(String(e)));
    child.on('close', (status) => done({ status: status ?? 1, out }));
  });
}

// Runs the steps of a job. `log` gets the output as it comes. Resolves to
// { failed: {step, tail} | undefined, ran: [{step, does}], skipped: [{step, why, does, publish}], remote: [step] }
// A skipped publish stage of another module has `publish: true`
// The steps that this OS cannot run and `remote` can run are run there, with the whole job: the
// other machine runs the job by its own list of checks, from its first step. `remote` lists them.
// With `screen: false`, a step that touches the screen is skipped too. With `ciOnly: false`, a
// step for the CI only is skipped too. It follows `screen` unless it is given: the hook gives
// `screen: false` alone, and skips both. With `alone: true`, the jobs that go on with it (`then`)
// do not run: each can then run by hand as a stage of its own (#1558). With `shard`, a job with
// shards (`shards`) runs as that shard of them, as a job of the matrix of the CI does
export async function runJob(
  name,
  { root = ROOT, strict = false, alone = strict, shard, remote, screen = true, ciOnly = screen, published = PUBLISHED, log = (s) => process.stdout.write(s) } = {},
) {
  const here = await runHere(name, { root, strict, alone, shard, screen, ciOnly, published, log });
  // A publish stage skipped here has no `of`: no other machine runs it
  const forRemote = (s) => remote && s.of !== undefined && commandOf(s.of, remote.platform) !== undefined;
  const result = { failed: here.failed, ran: here.ran, skipped: here.skipped.map(({ step, why, does, publish }) => ({ step, why, does, publish })), remote: [] };
  if (here.failed || !here.skipped.some(forRemote)) return result;
  log(`\n### ${name}（${remote.platform}）\n`);
  const there = await remote.runJob(name, { log });
  if (there.unreachable) {
    result.skipped = result.skipped.map((s, i) => ({ ...s, why: forRemote(here.skipped[i]) ? `${s.why}。${there.unreachable}` : s.why }));
    return result;
  }
  if (there.failed) return { ...result, failed: { step: `${there.failed.step}（${remote.platform}）`, tail: there.failed.tail } };
  const left = new Set(there.skipped.map((s) => s.step));
  return {
    failed: undefined,
    ran: result.ran,
    skipped: result.skipped.filter((s) => left.has(s.step)),
    remote: here.skipped.filter((s) => !left.has(s.step)).map((s) => s.step),
  };
}

// Runs the steps of a job that this OS can run. The skipped ones keep their step in `of`
async function runHere(name, { root, strict, alone, shard, screen, ciOnly, published, log }) {
  const job = JOBS[name];
  if (!job) throw new Error(`unknown job: ${name}`);
  const env = stepEnv();
  const skipped = [];
  const ran = [];
  // A wrong number would run a part of the tests as if it were the shard
  if (shard !== undefined && !(job.shards && Number.isInteger(shard) && shard >= 0 && shard < job.shards.count)) {
    const why = job.shards ? `シャードは0から${job.shards.count - 1}まで` : 'シャードのないジョブ';
    return { failed: { step: `--shard ${shard}`, tail: why }, ran, skipped };
  }
  // Out of the CI, and unless it runs alone, the jobs that go on with this one run here, after it
  const steps = [job, ...(alone ? [] : (job.then ?? []).map((part) => JOBS[part]))].flatMap((owner) =>
    owner.steps.map((step) => ({ ...step, cwd: step.cwd ?? owner.dir, env: { ...step.env, ...shardEnv(owner, shard) } })),
  );
  for (const step of steps) {
    const left = leftOut(step, { screen, ciOnly });
    if (left) {
      skipped.push({ step: step.run, why: left, does: step.does, of: step });
      continue;
    }
    const why = otherOs(step);
    if (why) {
      if (strict) return { failed: { step: step.run, tail: why }, ran, skipped };
      skipped.push({ step: step.run, why, does: step.does, of: step });
      continue;
    }
    // Before the first step that runs here, the publish stages of what the job uses (ADR 101). The
    // CI hands their dist/ from the job that publishes it
    if (!strict) {
      const publish = await publishFor([name], { root, screen, ciOnly, published, log, env, ran });
      skipped.push(...publish.skipped);
      if (publish.failed) return { failed: publish.failed, ran, skipped };
    }
    published.add(name);
    const failed = await runStep(step, { root, env, log });
    if (failed) return { failed, ran, skipped };
    ran.push({ step: step.run, does: step.does });
  }
  return { failed: undefined, ran, skipped };
}

// Runs the publish stages of the modules that the jobs use (ADR 101), each once in `published`.
// release-all builds the apps with the dist/ that they write. A stage is skipped as a step of a
// job is, and its dist/ may then be missing. Resolves to { failed, skipped } as `runJob` does
export async function publishFor(
  names,
  { root = ROOT, screen = true, ciOnly = screen, published = PUBLISHED, log = (s) => process.stdout.write(s), env = stepEnv(), ran = [] } = {},
) {
  const unknown = names.find((name) => !JOBS[name]);
  if (unknown !== undefined) throw new Error(`unknown job: ${unknown}`);
  const skipped = [];
  for (const publisher of [...new Set(names.flatMap(publishersOf))].filter((p) => !published.has(p))) {
    published.add(publisher);
    log(`\n### ${publisher}（公開の段）\n`);
    for (const owned of JOBS[publisher].steps.filter((s) => s.publish)) {
      const why = leftOut(owned, { screen, ciOnly }) ?? otherOs(owned);
      if (why) {
        skipped.push({ step: `${publisher}: ${owned.run}`, why, does: owned.does, publish: true });
        continue;
      }
      const failed = await runStep({ ...owned, cwd: owned.cwd ?? JOBS[publisher].dir }, { root, env, log });
      if (failed) return { failed: { ...failed, step: `${publisher}: ${failed.step}` }, skipped };
      ran.push({ step: `${publisher}: ${owned.run}`, does: owned.does, publish: true });
    }
  }
  return { failed: undefined, skipped };
}

// The environment of the steps: MSBUILD is found when it is not set
function stepEnv() {
  const env = { ...process.env };
  if (!env.MSBUILD) {
    const msbuild = findMsbuild();
    if (msbuild) env.MSBUILD = msbuild;
  }
  return env;
}

// The variables that make the steps of a job with shards run one of them: its number, and how many
// there are. Nothing without a number
function shardEnv(job, shard) {
  if (shard === undefined || !job.shards) return {};
  return { [job.shards.index]: String(shard), [job.shards.of]: String(job.shards.count) };
}

// Why the hook leaves out a step, or undefined
function leftOut(step, { screen, ciOnly }) {
  if (step.screen && !screen) return '画面に触れる';
  if (step.ciOnly && !ciOnly) return 'CIが回すので、フックは回さない';
  return undefined;
}

// Runs one step. Resolves to { step, tail } when it failed, or undefined
async function runStep(step, { root, env, log }) {
  const cwd = join(root, step.cwd);
  const unset = (step.needs ?? []).find((v) => !env[v]);
  if (unset) return { step: step.run, tail: `環境変数${unset}がない` };
  const absent = (step.programs ?? []).find((p) => !existsSync(join(root, p)));
  if (absent) return { step: step.run, tail: `${absent}がない` };
  log(`\n$ (${step.cwd}) ${step.run}\n`);
  // The variables are put in here, not by the shell: cmd.exe on Windows does not read `$NAME`
  const command = step.run.replace(/\$([A-Z_]+)/g, (_, v) => env[v] ?? '');
  const { status, out } = await runCommand(command, { cwd, env: { ...env, ...step.env }, log });
  return status === 0 ? undefined : { step: step.run, tail: out.trimEnd().split('\n').slice(-40).join('\n') };
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const [command, ...args] = process.argv.slice(2);
  const result = args.includes('--result');
  const alone = args.includes('--alone');
  const at = args.indexOf('--shard');
  const shard = at < 0 ? undefined : Number(args[at + 1]);
  const names = args.filter((a, i) => a !== '--result' && a !== '--alone' && (at < 0 || (i !== at && i !== at + 1)));
  if (command === 'run' && names.length === 1) {
    const strict = process.env.CI === 'true';
    const outcome = await runJob(names[0], { strict, alone: strict || alone, shard, remote: strict ? undefined : remoteFor() });
    const { failed, skipped } = outcome;
    for (const s of outcome.remote) console.log(`on the other machine: ${s}`);
    for (const s of skipped) console.log(`skipped: ${s.step} (${s.why})`);
    // The hook on another machine reads this line, when it ran the job here
    if (result) console.log(`${RESULT}${JSON.stringify({ failed, skipped })}`);
    if (failed) {
      console.error(`failed: ${failed.step}\n${failed.tail}`);
      process.exit(1);
    }
  } else if (command === 'publish' && names.length > 0) {
    const { failed, skipped } = await publishFor(names);
    for (const s of skipped) console.log(`skipped: ${s.step} (${s.why})`);
    if (failed) {
      console.error(`failed: ${failed.step}\n${failed.tail}`);
      process.exit(1);
    }
  } else if (command === 'jobs') {
    console.log(jobsFor(args).join('\n'));
    // On stderr: the plan job of the CI reads stdout as the list of the jobs
    const beta = betaLeftOut(args);
    if (beta.length > 0) {
      console.error(
        `left out as beta (ADR 092): ${beta.join(', ')} - neither the hook nor the CI runs it; run it by hand with: node scripts/checks.mjs run <job>`,
      );
    }
  } else if (command === 'changed' && (args.length === 1 || args.length === 2)) {
    // One line per file, and none for no file: xargs in the plan job gives each line to jobs
    process.stdout.write(changedFiles(args[0], args[1]).map((f) => `${f}\n`).join(''));
  } else if (command === 'log' && args.length === 0) {
    console.log(logFileFor());
  } else {
    console.error('usage: node scripts/checks.mjs run <job> [--alone] [--shard <number>] | publish <job>... | jobs <file>... | changed <event> [<head>] | log');
    process.exit(2);
  }
}
