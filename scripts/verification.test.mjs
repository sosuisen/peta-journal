// Guards the settings of the checks. A change that lowers the coverage floor, measures less, or
// takes a check out of the CI or of the hook fails here. Such a change needs the consent of the
// developer, and then a change of the values below too, so that it shows in the diff of this file.
//
// Run with `node --test "scripts/*.test.mjs"`. The `guard` job of scripts/checks.mjs runs it.

import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join, relative, resolve } from 'node:path';
import { test } from 'node:test';
import { JOBS, KINDS, PASSES, ROOT, betaLeftOut, changedFiles, commandOf, jobsFor, logFileFor, moduleOf, publishFor, publishersOf, reportOf, runJob, selects } from './checks.mjs';
import { internalDependencies, modulesOf, outsideReferences } from './internal-dependencies.mjs';
import { failedJobs, issueTitle, openIssues, openRerunIssues, rerunTests, rerunTitle, runJobs } from './main-failures.mjs';
import { tempFolder } from './temp-folder.mjs';

const read = (path) => readFileSync(join(ROOT, path), 'utf8');

const FLOOR = 90;

// The beta jobs: neither the hook before a pull request nor the CI runs them, whatever files
// changed. They are run by hand when their module is changed, and the pull request tells the
// result. The developer decides each flag, with an ADR (ADR 092, 2026-11-28). outliner-ios was the
// only one, and lost its flag with ADR 100 (#1481): no job is beta now, but the flag still works
const BETA = [];

// The files left out of the measurement, with the consent of the developer. The reasons are in the
// comments of each setting.
const RUST = {
  journal:
    'src[/\\\\]main\\.rs$|application[/\\\\]folder_chooser\\.rs$|infrastructure[/\\\\]launcher\\.rs$|infrastructure[/\\\\]pending_delete_prompt\\.rs$|[/\\\\]atlas[/\\\\]',
  client: '[/\\\\](journal|atlas)[/\\\\]|app-icon[/\\\\]src[/\\\\]main\\.rs$',
  atlas: '[/\\\\]journal[/\\\\]',
};

const VITEST = {
  'client/apps/web-app/todo': {
    provider: 'v8',
    include: ['src/**/*.{ts,tsx}'],
    exclude: ['src/**/*.test.{ts,tsx}'],
    thresholds: { lines: FLOOR },
  },
  'client/apps/web-app/outliner-react': {
    provider: 'v8',
    include: ['src/**/*.{ts,tsx}'],
    exclude: ['src/**/*.test.{ts,tsx}', 'src/test/**', 'src/border/**', 'src/wasm/**', 'src/layout.ts', 'src/main.tsx'],
    thresholds: { lines: FLOOR },
  },
};

// The step of each job that measures the coverage
const COVERAGE_STEP = {
  journal: 'cargo cov --summary-only',
  client: 'cargo cov --summary-only',
  atlas: 'cargo cov --summary-only',
  // The Lisp of outliner-emacs. Its Rust is measured with the client
  'emacs-e2e': 'node coverage.mjs',
  todo: 'npm run coverage',
  'outliner-react': 'npm run coverage',
  'memoview-win': 'dotnet build -t:Coverage',
  'stickies-win': 'dotnet build -t:Coverage',
  'stickies-mac': './coverage.sh',
  // The job that merges what every shard of the tests in the simulator counted (#1524)
  'outliner-ios-coverage': './coverage.sh report',
  // The job that adds up what the tests of the JVM and every shard of the tests on the device
  // counted (#1333)
  'outliner-android-coverage': 'node coverage.mjs report',
  // atlas.js, run by the e2e tests in Chromium (#1310)
  'outliner-react-e2e': 'node atlas-coverage.mjs',
};

// The coverage steps that run on one OS only: stickies-mac and outliner-ios build nowhere else, and
// the developer runs stickies-win on Windows only (#1085). The steps of outliner-android are shell
// scripts, for Linux. The CI runs them on that OS, where a step for another OS fails the job
const COVERAGE_OS = {
  'stickies-win': 'win32',
  'stickies-mac': 'darwin',
  'outliner-ios-coverage': 'darwin',
  'outliner-android-coverage': 'linux',
};

// The job and the step that run the common tests of each shell that has rules in
// client/tools/shell-check/rules (ADR 089). A shell whose job is not there yet names the issue
// that makes it. The common test of outliner-emacs is in Lisp, so ERT runs it (#1230). The job of
// a beta shell keeps the step, to be run by hand, but a change of the examples does not run it
// (ADR 092). The tests of the JVM of outliner-android, with its common test, run in the build of
// the coverage (`gradlew :app:coverageBuild`), which the hook leaves to the CI (#1342)
const COMMON_TESTS_STEP = {
  'outliner-react': { job: 'outliner-react', run: 'npm run coverage' },
  'outliner-emacs': {
    job: 'client',
    run: '"$PETA_EMACS" -Q --batch -L lisp -l lisp/test/peta-journal-test.el -f ert-run-tests-batch-and-exit',
  },
  'outliner-android': { job: 'outliner-android', run: 'node coverage.mjs build' },
  'outliner-ios': { job: 'outliner-ios', run: 'swift test' },
  'stickies-mac': { job: 'stickies-mac', run: 'swift test' },
  'stickies-win': { job: 'stickies-win', run: 'dotnet build -t:Coverage' },
};

// The job and the step that run the e2e tests of each shell that the developer decided to run in
// the CI (2026-11-27, #1083). The hook leaves them to the CI (2026-11-29, #1343)
const E2E_STEP = {
  'outliner-react': { job: 'outliner-react-e2e', run: 'npm run e2e', config: 'client/apps/web-app/outliner-react/e2e/playwright.config.ts' },
};

// The floor and the folder measured by coverage.sh of stickies-mac. App/, generated/ and
// ../swift-shared are left out, with the consent of the developer
const SWIFT = {
  'client/apps/native-app/stickies-mac/coverage.sh': { floor: String(FLOOR), measured: 'Sources/' },
};

// The floor, the folders and the files left out of coverage.sh of outliner-ios, which reads the
// result of xcodebuild. The two files only pass each call on to the SDK of Dropbox, and are left
// out with the consent of the developer (2026-11-25, #1088)
const XCCOV = {
  'client/apps/native-app/outliner-ios/coverage.sh': {
    floor: String(FLOOR),
    measured: 'App/ Sources/',
    excluded: 'Sources/PetaDropbox/SdkDropbox.swift Sources/PetaDropbox/DropboxSdk.swift',
  },
};

// The floor, the folder and the files left out of the coverage task of outliner-android, which
// reads the report of JaCoCo. generated/ is not in that folder. The two files only pass each call
// on to the SDK of Dropbox, as in outliner-ios, and are left out with the consent of the developer
// (2026-11-28, #1088)
const GRADLE = {
  'client/apps/native-app/outliner-android/app/build.gradle.kts': {
    floor: String(FLOOR),
    measured: 'src/main/kotlin',
    excluded: ['com/sosuisha/petajournal/dropbox/SdkDropbox.kt', 'com/sosuisha/petajournal/dropbox/DropboxSdk.kt'],
  },
};

// The floor of coverage.mjs of outliner-emacs, the files that undercover.el measures and the tests
// that it runs with. No file of lisp/ is left out
const ELISP = {
  script: 'client/apps/emacs/outliner/coverage.mjs',
  floor: String(FLOOR),
  setup: 'client/apps/emacs/outliner/lisp/test/peta-journal-coverage.el',
  measured: ['"lisp/*.el"', "(:report-format 'lcov)", '(:report-file (getenv "PETA_COVERAGE_REPORT"))', '(:send-report nil)'],
  tests: ['lisp/test/peta-journal-test.el', 'lisp/test/peta-journal-e2e.el'],
};

// The floor of atlas-coverage.mjs, which adds up what the e2e tests counted of atlas.js, and how
// the tests know atlas.js among the scripts of a page: by its class. Nothing of it is left out
// (#1310)
const ATLAS_JS = {
  script: 'client/apps/web-app/outliner-react/e2e/atlas-coverage.mjs',
  floor: String(FLOOR),
  fixture: 'client/apps/web-app/outliner-react/e2e/tests/atlas-coverage.ts',
  known: "entry.source?.includes('class AtlasCanvas')",
};

// The arguments of coverlet.console in the Coverage target of each C# test project
// The options of each coverlet command in the Coverage target of each C# test project, in order.
// The last command adds up what the commands before it measured, and fails under the floor
const STICKIES_MEASURED = [
  '--include "[PetaBorder]*"',
  '--include "[PetaScreens]*"',
  // The files left out with the consent of the developer (2026-11-25, #1085)
  '--exclude-by-file "**/obj/**"',
  '--exclude-by-file "**/PetaScreens/Launch.cs"',
  '--exclude-by-file "**/PetaScreens/RowView.Drop.cs"',
];
const DOTNET_FLOOR = [`--threshold ${FLOOR}`, '--threshold-type line', '--threshold-stat total'];
const DOTNET = {
  'client/apps/webview-app/memoview-win/memoview-tests/MemoView.Tests.csproj': [
    ['--include-test-assembly', '--exclude-by-file "**/memoview-tests/**"', ...DOTNET_FLOOR],
  ],
  'client/apps/native-app/stickies-win/PetaBorder.Tests/PetaBorder.Tests.csproj': [
    // The tests of the windows
    STICKIES_MEASURED,
    // The tests of PetaBorder, added to those of the windows
    [...STICKIES_MEASURED, '--merge-with coverage/screens.json', ...DOTNET_FLOOR],
  ],
};

// The options of each coverlet command of a csproj, each option with its value
function coverletOptions(project) {
  const targets = [...read(project).matchAll(/<Target Name="Coverage"[\s\S]*?<\/Target>/g)];
  assert.equal(targets.length, 1, `${project}: one Coverage target`);
  return [...targets[0][0].matchAll(/Command="([^"]*)"/g)]
    .map((m) => m[1].replaceAll('&quot;', '"'))
    .filter((command) => command.startsWith('dotnet coverlet '))
    .map((command) =>
      // The first option names the assembly. The others name how to run its tests and where
      // the report goes
      command
        .split(/ (?=--)/)
        .slice(1)
        .filter((o) => !/^--(target|targetargs|format|output) /.test(o)),
    );
}

// The strings of the `cov` alias in .cargo/config.toml, unescaped
function covAlias(workspace) {
  const text = read(`${workspace}/.cargo/config.toml`);
  const block = text.match(/^cov = \[([\s\S]*?)^\]/m);
  assert.ok(block, `${workspace}: no cov alias`);
  return [...block[1].matchAll(/"((?:[^"\\]|\\.)*)"/g)].map((m) => m[1].replace(/\\(.)/g, '$1'));
}

const valueAfter = (args, flag) => {
  const i = args.indexOf(flag);
  return i < 0 ? undefined : args[i + 1];
};

// The package names of the members of a Rust workspace
function members(workspace) {
  const text = read(`${workspace}/Cargo.toml`);
  const list = text.match(/^members = \[([\s\S]*?)^\]/m);
  if (!list) return undefined;
  return [...list[1].matchAll(/^\s*"([^"]+)"/gm)].map(
    (m) => read(`${workspace}/${m[1]}/Cargo.toml`).match(/^name = "([^"]+)"/m)[1],
  );
}

// The `coverage` object of a vitest.config.ts. It holds only literals, so it is read as a value
function vitestCoverage(app) {
  const text = read(`${app}/vitest.config.ts`).replace(/^\s*\/\/.*$/gm, '');
  const start = text.indexOf('coverage: {');
  assert.ok(start >= 0, `${app}: no coverage settings`);
  assert.equal(text.indexOf('coverage:', start + 1), -1, `${app}: coverage is set twice`);
  let depth = 0;
  let end = text.indexOf('{', start);
  do {
    if (text[end] === '{') depth++;
    if (text[end] === '}') depth--;
    end++;
  } while (depth > 0);
  const { reporter: _, ...rest } = new Function(`return (${text.slice(text.indexOf('{', start), end)})`)();
  return rest;
}

// Rustの各ワークスペースは、9割未満で失敗し、了解した除外のほかは測る。
test('each rust workspace fails under the floor and leaves out only the agreed files', () => {
  for (const [workspace, ignored] of Object.entries(RUST)) {
    const args = covAlias(workspace);
    assert.equal(valueAfter(args, '--fail-under-lines'), String(FLOOR), workspace);
    // `null`: the workspace leaves no file out, and the alias has no regex at all
    const regexes = ignored === null ? 0 : 1;
    assert.equal(args.filter((a) => a === '--ignore-filename-regex').length, regexes, workspace);
    if (ignored !== null) assert.equal(valueAfter(args, '--ignore-filename-regex'), ignored, workspace);
    // Without it, some crates were not instrumented on Windows, and the report left them out
    assert.ok(args.includes('--no-rustc-wrapper'), workspace);
  }
});

// Rustのワークスペースのクレートは、すべて測る。
test('every crate of a rust workspace is measured', () => {
  for (const workspace of Object.keys(RUST)) {
    const crates = members(workspace);
    const args = covAlias(workspace);
    const measured = args.flatMap((a, i) => (args[i - 1] === '-p' ? [a] : []));
    if (!crates) {
      // A workspace of one package: the alias measures it all
      assert.deepEqual(measured, [], workspace);
      continue;
    }
    assert.ok(!args.includes('--exclude'), workspace);
    assert.deepEqual([...measured].sort(), [...crates].sort(), workspace);
  }
});

// TypeScriptのアプリは、9割未満で失敗し、了解した除外のほかは測る。
test('each typescript app fails under the floor and leaves out only the agreed files', () => {
  for (const [app, expected] of Object.entries(VITEST)) {
    assert.deepEqual(vitestCoverage(app), expected, app);
    // The floor can be changed from the command line too
    assert.equal(JSON.parse(read(`${app}/package.json`)).scripts.coverage, 'vitest run --coverage', app);
  }
});

// カバレッジを測るジョブは、どれもカバレッジの段を持ち、その段はCIでは飛ばされない。
test('each job measures the coverage in a step that the ci never skips', () => {
  for (const [job, run] of Object.entries(COVERAGE_STEP)) {
    const step = JOBS[job].steps.find((s) => s.run === run);
    assert.ok(step, `${job}: no step "${run}"`);
    assert.equal(step.needs, undefined, job);
    assert.equal(step.os, COVERAGE_OS[job], job);
    assert.equal(step.tools, undefined, job);
  }
});

// What a step does, as the hook tells it (#1648). A job passes in the hook only when it ran a step
// that builds or tests its code. A change to these lists shows in the diff of this file
const STEP_KINDS = ['prepare', 'check', 'build', 'test', 'coverage', 'tooling'];
const PASSING_KINDS = ['build', 'test'];

// どのジョブのどの段も、何をする段かを名乗る。フックは、ビルドかテストの段を1つも回していないジョブを、通ったと言わない（#1648）。
test('every step of every job says what it does, and only a build or a test makes a job pass', () => {
  assert.deepEqual(Object.keys(KINDS), STEP_KINDS);
  assert.deepEqual(PASSES, PASSING_KINDS);
  for (const [name, job] of Object.entries(JOBS)) {
    for (const step of job.steps) assert.ok(STEP_KINDS.includes(step.does), `${name}: "${step.run}" does ${step.does}`);
  }
});

// 回ったテストの数を集めて基準と比べるだけの段は、カバレッジの集計の段で、ジョブを通ったことにしない。ciOnlyの印を外しても、集計だけでは通ったと言わない（#1656の見直し）。
test('a step that only adds up the coverage of tests run before it is a coverage step, which does not make a job pass', () => {
  const adding = [
    ['outliner-react-e2e', 'node atlas-coverage.mjs'],
    ['outliner-ios-coverage', './coverage.sh report'],
    ['outliner-android-coverage', 'node coverage.mjs report'],
  ];
  for (const [job, run] of adding) {
    const step = JOBS[job]?.steps.find((s) => s.run === run);
    assert.ok(step, `${job}: no step "${run}"`);
    assert.equal(step.does, 'coverage', `${job}: "${run}"`);
  }
  assert.ok(!PASSES.includes('coverage'));
  const line = reportOf('job', { ran: [{ step: 'add up', does: 'coverage' }], skipped: [{ step: 'tests', why: 'ciOnly', does: 'test' }] });
  assert.match(line, /^job: 通ったことにはなりません。/);
});

// ビルドとテストの段を持たないジョブは、すべての段を回すと、そう言う。通ったとも、通ったことにはならないとも言わない（#1656の見直し）。
test('the hook says a job has no build or test step when it ran all of its steps and has none', () => {
  const prepare = (n) => ({ step: `copy ${n}`, does: 'prepare' });
  assert.equal(
    reportOf('atlas-web', { ran: [1, 2, 3, 4].map(prepare), skipped: [] }),
    'atlas-web: ビルドとテストの段はありません。4段（準備4）をすべて回しました。',
  );
  // One left to the CI: what ran is still not a build or a test
  assert.match(reportOf('atlas-web', { ran: [1, 2, 3].map(prepare), skipped: [{ ...prepare(4), why: 'ciOnly' }] }), /^atlas-web: 通ったことにはなりません。/);
});

// ほかのモジュールの公開の段を、この機械で回したら、そう言う。その段では、ジョブは通ったことにならない（#1656の見直し）。
test('the hook names the publish stages of other modules that ran here, and they do not make a job pass', () => {
  const line = reportOf('outliner-react', {
    ran: [
      { step: 'client-web-bridge: wasm-pack build', does: 'build', publish: true },
      { step: 'npm ci', does: 'prepare' },
    ],
    skipped: [{ step: 'npm test', why: 'ciOnly', does: 'test' }],
  });
  assert.equal(
    line,
    'outliner-react: 通ったことにはなりません。ビルドとテストの段を、この機械では1つも回していません。2段のうち1段（準備1）を回しました。残りの1段（テスト1）は、CIが回します。ほかのモジュールの公開の段1段（ビルド1）を回しました。',
  );
});

// 何をするかを名乗らない段があっても、空の括弧を出さない。
test('the hook prints no empty brackets for a step that does not say what it does', () => {
  assert.equal(reportOf('old', { ran: [{ step: 'x' }], skipped: [] }), 'old: 通ったことにはなりません。ビルドとテストの段を、この機械では1つも回していません。1段をすべて回しました。');
});

// ルールのあるどのシェルも、共通のテストを回す段をジョブに持つか、ジョブを作るissueを持つ。共通のテストの例が変われば、そのジョブが回る（ADR 089）。
// betaのジョブだけは、段を持つが、例が変わっても回らない（ADR 092）。
test('each shell with rules runs the common tests in a step of its job, which runs when the examples change unless it is beta', () => {
  const rules = join(ROOT, 'client', 'tools', 'shell-check', 'rules');
  const shells = readdirSync(rules)
    .filter((name) => name.endsWith('.toml') && name !== 'core.toml')
    .map((name) => name.replace(/\.toml$/, ''))
    .sort();
  assert.deepEqual(Object.keys(COMMON_TESTS_STEP).sort(), shells);
  for (const [shell, { job, run, pending }] of Object.entries(COMMON_TESTS_STEP)) {
    if (pending !== undefined) {
      assert.ok(Number.isInteger(pending) && pending > 0, `${shell}: pending needs an issue`);
      continue;
    }
    assert.ok(
      JOBS[job]?.steps.some((s) => s.run === run),
      `${shell}: the job ${job} has no step "${run}"`,
    );
    for (const examples of readdirSync(join(ROOT, 'client', 'tools', 'shell-check', 'common'))) {
      const file = `client/tools/shell-check/common/${examples}`;
      assert.equal(jobsFor([file]).includes(job), !BETA.includes(job), `${shell}: ${file}`);
    }
  }
});

// The rules of each shell with rules in client/tools/shell-check/rules, as its name and the text
function shellRules() {
  const rules = join(ROOT, 'client', 'tools', 'shell-check', 'rules');
  const shells = readdirSync(rules)
    .filter((name) => name.endsWith('.toml') && name !== 'core.toml')
    .map((name) => ({ shell: name.replace(/\.toml$/, ''), text: readFileSync(join(rules, name), 'utf8') }));
  assert.ok(shells.length > 0);
  return shells;
}

// The folders in a list of TOML, such as `sources` of the rules
const foldersIn = (list) => [...list.matchAll(/"([^"]+)"/g)].map((m) => m[1]);

// Fails unless each of the files picks a job with a step that runs the check `check` of shell-check
// for `shell`, on every OS, in the hook and in the CI. The `cargo test --workspace` of client runs
// every check for every shell (tests/repository.rs)
function assertPicksAJobThatRuns(check, shell, files) {
  const steps = ['client: cargo test --workspace', `client: cargo run -q -p shell-check -- ${check} ${shell}`];
  const runs = (job) =>
    JOBS[job].steps.some(
      (s) => s.os === undefined && !s.ciOnly && !s.screen && steps.includes(`${s.cwd ?? JOBS[job].dir}: ${s.run}`),
    );
  for (const file of files) {
    assert.ok(
      jobsFor([file]).some(runs),
      `${shell}: ${file} picks ${jobsFor([file]).join(', ')}, and none runs ${check} for ${shell}`,
    );
  }
}

// ルールのあるどのシェルのソースを変えても、そのシェルのS2を回す段のあるジョブが選ばれる。段は、どのOSでも回り、フックもCIも回す（ADR 064、#1365）。
// clientのジョブの`cargo test --workspace`は、shell-checkのテスト（tests/repository.rs）で、すべてのシェルのS2を回す。
test('a change to the sources of any shell with rules picks a job that runs s2 for that shell', () => {
  for (const { shell, text } of shellRules()) {
    const sources = text.match(/^sources = \[([^\]]*)\]/m)?.[1];
    assert.ok(sources, `${shell}: no sources in its rules`);
    const folders = foldersIn(sources);
    assert.ok(folders.length > 0, shell);
    assertPicksAJobThatRuns('s2', shell, folders.map((folder) => `${folder}/a`));
  }
});

// ルールのあるどのシェルのソース、テストのフォルダー、共通のテストのファイルを変えても、そのシェルの共通のテストの検査を回す段のあるジョブが選ばれる。段は、どのOSでも回り、フックもCIも回す（ADR 089、#1371）。
// clientのジョブの`cargo test --workspace`は、shell-checkのテスト（tests/repository.rs）で、すべてのシェルの検査を回す。
test('a change to the sources or the tests of any shell with rules picks a job that runs the common check for that shell', () => {
  for (const { shell, text } of shellRules()) {
    const sources = text.match(/^sources = \[([^\]]*)\]/m)?.[1];
    assert.ok(sources, `${shell}: no sources in its rules`);
    const tests = text.match(/^\[common\]\r?\ntests = \[([^\]]*)\]/m)?.[1];
    assert.ok(tests, `${shell}: no tests under [common] in its rules`);
    const files = [...text.matchAll(/^test = "([^"]+)"/gm)].map((m) => m[1]);
    assert.ok(files.length > 0, shell);
    assertPicksAJobThatRuns('common', shell, [
      ...[...foldersIn(sources), ...foldersIn(tests)].map((folder) => `${folder}/a`),
      ...files,
    ]);
  }
});

// [waits]を持つどのシェルの画面のテストを変えても、そのシェルの時間の待ちの検査を回す段のあるジョブが選ばれる。段は、どのOSでも回り、フックもCIも回す（#1602）。
// clientのジョブの`cargo test --workspace`は、shell-checkのテスト（tests/repository.rs）で、画面のテストのあるすべてのシェルの検査を回す。
test('a change to the screen tests of any shell with waits in its rules picks a job that runs the waits check for that shell', () => {
  const withWaits = shellRules().filter(({ text }) => /^\[waits\]/m.test(text));
  assert.deepEqual(
    withWaits.map(({ shell }) => shell).sort(),
    ['outliner-android', 'outliner-ios', 'outliner-react', 'stickies-mac', 'stickies-win'],
  );
  for (const { shell, text } of withWaits) {
    const tests = text.match(/^\[waits\]\r?\ntests = \[([^\]]*)\]/m)?.[1];
    assert.ok(tests, `${shell}: no tests under [waits] in its rules`);
    const folders = foldersIn(tests);
    assert.ok(folders.length > 0, shell);
    assertPicksAJobThatRuns('waits', shell, folders.map((folder) => `${folder}/a`));
  }
});

// S1のルールのあるどの境界のソースか、そのルールを変えても、その境界のS1を回す段のあるジョブが選ばれる。段は、どのOSでも回り、フックもCIも回す（ADR 064、#1052）。
// clientのジョブの`cargo test --workspace`は、shell-checkのテスト（tests/repository.rs）で、すべての境界のS1を回す。journal-serverは`journal`のワークスペースにあるが、shell-checkはそのソースを読むだけなので、clientのジョブが選ばれればよい。
test('a change to the sources or the rules of any boundary with s1 rules picks a job that runs s1 for that boundary', () => {
  const folder = join(ROOT, 'client', 'tools', 'shell-check', 'rules', 's1');
  const boundaries = readdirSync(folder)
    .filter((name) => name.endsWith('.toml') && name !== 'core.toml')
    .map((name) => ({ boundary: name.replace(/\.toml$/, ''), text: readFileSync(join(folder, name), 'utf8') }));
  assert.ok(boundaries.length > 0);
  for (const { boundary, text } of boundaries) {
    const sources = text.match(/^sources = \[([^\]]*)\]/m)?.[1];
    assert.ok(sources, `${boundary}: no sources in its rules`);
    const folders = foldersIn(sources);
    assert.ok(folders.length > 0, boundary);
    assertPicksAJobThatRuns('s1', boundary, [
      ...folders.map((f) => `${f}/a.rs`),
      `client/tools/shell-check/rules/s1/${boundary}.toml`,
      'client/tools/shell-check/rules/s1/core.toml',
    ]);
  }
});

// The crates that may depend on client-core directly (client/deny.toml): the facade, and the two
// crates that perform the effects of the core from the inside, which are no shell (ADR 095, #1390)
const CLIENT_CORE_WRAPPERS = ['client-core-api', 'client-api-http', 'client-api-embedded'];

// clientのワークスペースのどのCargo.tomlとdeny.tomlを変えても、cargo-denyでclient-coreへの直接の依存を確かめる段のあるジョブが選ばれる。段は、どのOSでも回り、フックもCIも回し、CIはcargo-denyを入れる（ADR 095）。
test('a change to the manifest of any crate of client picks a job that runs cargo deny on the direct dependents of client-core', () => {
  const step = JOBS.client.steps.find((s) => s.run === 'cargo deny check bans');
  assert.ok(step, 'client: no step of cargo deny');
  assert.deepEqual(Object.keys(step), ['does', 'run'], 'client: the step of cargo deny is for one os or left to the ci');

  const deny = read('client/deny.toml');
  const ban = deny.match(/\{ crate = "client-core", wrappers = \[([^\]]*)\]/);
  assert.ok(ban, 'client/deny.toml bans no crate depending on client-core');
  assert.deepEqual([...ban[1].matchAll(/"([^"]+)"/g)].map((m) => m[1]), CLIENT_CORE_WRAPPERS);

  const block = ciJob('rust');
  assert.match(block, /- if: matrix\.workspace == 'client'\n\s+uses: taiki-e\/install-action@v2\n\s+with:\n\s+tool: cargo-deny@\d+\.\d+\.\d+\n/);

  const crates = read('client/Cargo.toml').match(/^members = \[([\s\S]*?)^\]/m)[1];
  const manifests = [...crates.matchAll(/^\s*"([^"]+)"/gm)].map((m) => `client/${m[1]}/Cargo.toml`);
  assert.ok(manifests.length > 0);
  for (const file of [...manifests, 'client/Cargo.toml', 'client/deny.toml']) {
    assert.ok(jobsFor([file]).includes('client'), `${file} picks ${jobsFor([file]).join(', ')}, not client`);
  }
});

// e2eのテストは、CIが飛ばさない段で回り、シェルかサーバーのファイルが変われば回る（開発者が決めた、#1083）。
// フックは、e2eのジョブのどの段もCIに任せる。CIのほうが速く、同じ段を回すためである（開発者が決めた、2026-11-29、#1343）。
test('the e2e tests run in a step that the ci never skips and the hook leaves to the ci, when the shell or the server changes', () => {
  for (const [shell, { job, run }] of Object.entries(E2E_STEP)) {
    const step = JOBS[job]?.steps.find((s) => s.run === run);
    assert.ok(step, `${shell}: the job ${job} has no step "${run}"`);
    assert.equal(step.os, undefined, shell);
    assert.equal(step.screen, undefined, shell);
    assert.equal(step.needs, undefined, shell);
    assert.deepEqual(
      JOBS[job].steps.map((s) => s.ciOnly),
      JOBS[job].steps.map(() => true),
      shell,
    );
    for (const file of [`${JOBS[job].dir}/tests/outline.spec.ts`, 'client/apps/web-app/outliner-react/src/App.tsx', 'journal/journal-server/src/main.rs']) {
      assert.ok(jobsFor([file]).includes(job), `${shell}: ${file}`);
    }
  }
});

// e2eのテストは、自分で起こしたサーバーとだけ話す。そのサーバーは、開発者のサーバー（8087）と違うポートで、一時フォルダーだけに書く。動いているサーバーは使わない。
test('the e2e tests talk only to a server of their own, on another port, in a throwaway folder', () => {
  for (const [shell, { config }] of Object.entries(E2E_STEP)) {
    const text = read(config);
    assert.match(text, /^export const serverPort = 8187;$/m, shell);
    assert.match(text, /^export const dataDir = mkdtempSync\(/m, shell);
    assert.match(text, /'--throwaway-dir',\n\s*JSON\.stringify\(dataDir\),/, shell);
    assert.match(text, /\n\s*reuseExistingServer: false,\n/, shell);
    // The setup refuses a server whose markdown folder is outside dataDir
    assert.match(text, /\n\s*globalSetup: '\.\/tests\/global-setup\.ts',\n/, shell);
  }
});

// Swiftのカバレッジのスクリプトは、9割未満で失敗し、了解した範囲を測る。
test('each swift coverage script fails under the floor and measures the agreed folder', () => {
  for (const [script, expected] of Object.entries(SWIFT)) {
    const text = read(script);
    const floors = [...text.matchAll(/^floor=(.*)$/gm)].map((m) => m[1]);
    assert.deepEqual(floors, [expected.floor], script);
    const reports = [...text.matchAll(/llvm-cov report [\s\S]*?-instr-profile="[^"]+" (\S+)\)/g)].map((m) => m[1]);
    assert.deepEqual(reports, [expected.measured], script);
    // A filter of llvm-cov would leave files out of that folder
    assert.ok(!/-ignore-filename-regex/.test(text), script);
  }
});

// xcodebuildの結果を読むカバレッジのスクリプトは、9割未満で失敗し、了解したフォルダーを、了解したファイルだけ除いて測る。
test('each xcodebuild coverage script fails under the floor and measures the agreed folders', () => {
  for (const [script, expected] of Object.entries(XCCOV)) {
    const text = read(script);
    const value = (name) => [...text.matchAll(new RegExp(`^${name}=(.*)$`, 'gm'))].map((m) => m[1].replace(/^"|"$/g, ''));
    assert.deepEqual(value('floor'), [expected.floor], script);
    assert.deepEqual(value('measured'), [expected.measured], script);
    assert.deepEqual(value('excluded'), [expected.excluded], script);
    // Each file of those folders is read, and the tests run with the coverage on
    assert.match(text, /for folder in \$measured; do/, script);
    assert.match(text, /-enableCodeCoverage YES build-for-testing/, script);
    assert.match(text, /test-without-building -xctestrun "\$xctestrun" \\\n\s+-destination "[^"]+" -enableCodeCoverage YES /, script);
    // A failed test runs once more in its shard, as on Android, and no more (#1524)
    assert.match(text, / -retry-tests-on-failure -test-iterations 2 /, script);
    // The report checks that the shards ran each test once before it counts the lines of all of them
    assert.match(text, /\nreport\(\) \{\n {4}node shards\.mjs check "\$shards"\n[^}]*xcrun xcresulttool merge "\$@"[^}]*\n {4}measure\n\}/, script);
  }
});

// outliner-iosのシャードは、テストの前にシミュレーターを温める。作ったアプリを入れて一度起動し、終えてから回す。新しいシミュレーターでは、プロセスの最初のテストの待ちが、始めの費用で10秒の上限を超えることがあった（#1176、#1553）。テストと待ちの上限は変えない。
test('each shard of outliner-ios warms the simulator with the app once before the tests', () => {
  const text = read('client/apps/native-app/outliner-ios/coverage.sh');
  const shard = text.match(/\nshard\(\) \{\n([\s\S]*?)\n\}\n/)[1];
  const warmAt = shard.indexOf('\n    warm\n');
  assert.ok(warmAt > shard.indexOf('xcrun simctl bootstatus "$device"'), shard);
  assert.ok(warmAt < shard.indexOf('xcodebuild test-without-building'), shard);
  const warm = text.match(/\nwarm\(\) \{\n([\s\S]*?)\n\}\n/)[1];
  assert.match(warm, /xcrun simctl install "\$device" "?build\/Build\/Products\/Debug-iphonesimulator\/PetaJournal\.app"?/);
  assert.match(warm, /xcrun simctl launch "\$device" com\.sosuisha\.petajournal/);
  assert.match(warm, /xcrun simctl terminate "\$device" com\.sosuisha\.petajournal/);
});

// outliner-iosのシャードは、画面のテストが落ちたとき、テストがアプリを終える前に、アプリのスレッドのsampleを取る。待ちの時間切れは、アプリが止まっていたことがあり、止まった所が分からなかった（#1813）。画面のテストのクラスは、どれもそれを頼む。
test('each shard of outliner-ios samples the app when a test of the screen fails', () => {
  const dir = 'client/apps/native-app/outliner-ios';
  const text = read(`${dir}/coverage.sh`);
  const shard = text.match(/\nshard\(\) \{\n([\s\S]*?)\n\}\n/)[1];
  const startAt = shard.indexOf('    watch_hangs "$hangs" "$udid" &\n');
  const testAt = shard.indexOf('TEST_RUNNER_PETA_HANGS=$hangs caffeinate -dimsu xcodebuild test-without-building');
  assert.ok(startAt > 0 && testAt > startAt, shard);
  assert.ok(shard.indexOf('kill "$watcher" "$sampler"') > testAt, shard);
  // The samples go with the shard, into the artifact of the CI
  assert.match(shard, /\n {4}hangs=\$here\/\$dir\/hangs\n/);
  const watch = text.match(/\nwatch_hangs\(\) \{\n([\s\S]*?)\n\}\n/)[1];
  assert.match(watch, /sample "\$pid" 3 -file "\$name\.sample\.txt"/);
  assert.match(watch, /: >"\$name\.done"/);
  const hangs = read(`${dir}/UITests/Hangs.swift`);
  assert.match(hangs, /environment\["PETA_HANGS"\]/);
  assert.match(hangs, /\.request"\)/);
  assert.match(hangs, /\.done"\)/);
  for (const file of readdirSync(join(ROOT, dir, 'UITests')).filter((f) => f.endsWith('Tests.swift'))) {
    assert.match(read(`${dir}/UITests/${file}`), /override class func setUp\(\) \{\n {8}super\.setUp\(\)\n {8}Hangs\.watch\(\)\n/, file);
  }
});

// outliner-iosのシャードは、テストのシミュレーターで、キーボードの自動修正、予測、予測のインライン表示を切り、起動したシミュレーターが切れたと読むことを確かめてから回す。切るのは、このスクリプトが作るテスト用のシミュレーターと、CIのランナーのものだけである。開発者がふだん使うシミュレーターの設定は変えない（#1533）。
test('each shard of outliner-ios turns off the guesses of the keyboard, only in a simulator of the tests', () => {
  const text = read('client/apps/native-app/outliner-ios/coverage.sh');
  const off = text.match(/\nkeyboard_off="([^"]*)"\n/)[1].split('\n');
  assert.deepEqual(off, [
    'com.apple.keyboard.preferences KeyboardAutocorrection',
    'com.apple.keyboard.predictive KeyboardPrediction',
    'com.apple.keyboard.predictive KeyboardInlineCompletion',
  ]);
  // Only the simulator that the script makes, or one of a runner of the CI
  assert.match(text, /\ntests_device="PetaJournal tests"\n/);
  const ours = text.match(/\nkeyboard_ours\(\) \{\n([\s\S]*?)\n\}\n/)[1];
  assert.equal(ours.trim(), '[ "$device" = "$tests_device" ] || [ "${GITHUB_ACTIONS:-}" = true ]');
  const settings = text.match(/\nkeyboard_settings\(\) \{\n([\s\S]*?)\n\}\n/)[1];
  assert.match(settings, /^ {4}if ! keyboard_ours; then\n[^\n]*\n {8}return\n/);
  assert.match(settings, /plutil -replace "\$key" -bool NO "\$prefs\/\$domain\.plist"/);
  const check = text.match(/\nkeyboard_check\(\) \{\n([\s\S]*?)\n\}\n/)[1];
  assert.match(check, /^ {4}keyboard_ours \|\| return 0\n/);
  assert.match(check, /defaults read "\$domain" "\$key"[^\n]*" != 0 \]; then\n[^\n]*\n {12}exit 1\n/);
  // The settings are written before the simulator starts, and read back before the tests
  const shard = text.match(/\nshard\(\) \{\n([\s\S]*?)\n\}\n/)[1];
  const settingsAt = shard.indexOf('\n    keyboard_settings\n');
  const checkAt = shard.indexOf('\n    keyboard_check\n');
  assert.ok(settingsAt > 0 && settingsAt < shard.indexOf('xcrun simctl boot "$device"'), shard);
  assert.ok(checkAt > shard.indexOf('xcrun simctl bootstatus "$device"'), shard);
  assert.ok(checkAt < shard.indexOf('\n    warm\n'), shard);
  const boot = text.match(/\nboot\)\n([\s\S]*?)\n {4};;\n/)[1];
  assert.ok(boot.indexOf('keyboard_settings') > 0 && boot.indexOf('keyboard_settings') < boot.indexOf('xcrun simctl boot'), boot);
});

// Gradleのカバレッジのタスクは、9割未満で失敗し、了解したフォルダーを、JVMのテストと端末のテストの両方で測る。
test('each gradle coverage task fails under the floor and measures the agreed folder with both kinds of tests', () => {
  for (const [script, expected] of Object.entries(GRADLE)) {
    const text = read(script);
    const value = (name) => [...text.matchAll(new RegExp(`^val ${name} = (.*)$`, 'gm'))].map((m) => m[1]);
    assert.deepEqual(value('coverageFloor'), [expected.floor], script);
    assert.deepEqual(value('coverageMeasured'), [`"${expected.measured}"`], script);
    const excluded = text.match(/^val coverageExcluded =\s*listOf(?:<String>)?\(([^)]*)\)/m);
    assert.ok(excluded, script);
    assert.deepEqual([...excluded[1].matchAll(/"([^"]*)"/g)].map((m) => m[1]), expected.excluded, script);
    // A file left out that is gone would leave out nothing, and hide that the list is old
    for (const file of expected.excluded) {
      assert.ok(existsSync(join(ROOT, dirname(script), expected.measured, file)), file);
    }
    assert.match(text, /if \(percent < floor\) throw GradleException\(/, script);
    // The tests on a device run most of the code. Without them, the number would be of a few files.
    // The task reads the counts of both kinds, of every shard, and fails without one kind
    assert.match(text, /fileTree\(unitTests\) \{ include\("\*\*\/\*\.exec"\) \},\n {8}fileTree\(deviceTests\) \{ include\("\*\*\/\*\.ec"\) \},\n/, script);
    assert.match(text, /for \(counts in listOf\(unitTests, deviceTests\)\) \{\n {12}if \(counts\.get\(\)\.asFileTree\.isEmpty\)\n {16}throw GradleException/, script);
    const devices = text.match(/val deviceTests = layout\.buildDirectory\.dir\("([^"]+)"\)/)?.[1];
    assert.match(read(join(dirname(script), '..', 'coverage.mjs')), new RegExp(`export const DEVICE_TESTS = 'app/build/${devices}';`), script);
    // A filter of the classes would leave files out of that folder. The one filter is of ktfmt
    assert.equal(text.match(/\bexcludes?\b/g)?.length, 1, script);
  }
});

// Emacs Lispのカバレッジのスクリプトは、9割未満で失敗し、lisp/のすべてのファイルを、バッファのテストとE2Eテストで測る。
test('the emacs lisp coverage script fails under the floor and measures every file of lisp', () => {
  const script = read(ELISP.script);
  const floors = [...script.matchAll(/^const FLOOR = (.*);$/gm)].map((m) => m[1]);
  assert.deepEqual(floors, [ELISP.floor]);
  assert.match(script, /^if \(hit \* 100 < FLOOR \* total\) fail\(/m);
  // A file of lisp/ that is not in the report fails the run
  assert.match(script, /^if \(unmeasured\.length > 0\) fail\(/m);
  const loaded = [...script.matchAll(/'-l', '([^']+)'/g)].map((m) => m[1]);
  assert.deepEqual(loaded, [ELISP.setup.replace('client/apps/emacs/outliner/', ''), ...ELISP.tests]);
  // The one call of undercover, each argument on its own line: an (:exclude ...) would show here
  const call = read(ELISP.setup).match(/^\(undercover ([\s\S]*?)\)\n\n/m)[1];
  assert.deepEqual(
    call.split(/\n\s*/).map((s) => s.trim()),
    ELISP.measured,
  );
});

// atlas.jsのカバレッジのスクリプトは、e2eのテストが数えたものを足し、9割未満で失敗する。atlas.jsのどの部分も外さない。
test('the coverage script of atlas.js fails under the floor and leaves nothing of atlas.js out', () => {
  const script = read(ATLAS_JS.script);
  const floors = [...script.matchAll(/^const FLOOR = (.*);$/gm)].map((m) => m[1]);
  assert.deepEqual(floors, [ATLAS_JS.floor]);
  assert.match(script, /^if \(typeof lines !== 'number' \|\| lines < FLOOR\) \{$/m);
  // A run that counted nothing fails too
  assert.match(script, /^if \(files\.length === 0\) \{$/m);
  // No filter of MCR leaves a part out
  assert.doesNotMatch(script, /Filter|v8 ignore/);
  const fixture = read(ATLAS_JS.fixture);
  assert.ok(fixture.includes(ATLAS_JS.known), 'the fixture knows atlas.js by another mark');
  assert.match(fixture, /\{ auto: true \}/);
  assert.doesNotMatch(read('atlas/web/atlas.js'), /(v8|c8|istanbul) ignore/);
  // Nor its source, atlas.ts, whose comments the build keeps (#1355)
  assert.doesNotMatch(read('atlas/web/atlas.ts'), /(v8|c8|istanbul) ignore/);
  // A change of atlas.js is measured. atlas.ts is not in the uses of the e2e tests (ADR 100): a
  // change of it alone fails the atlas job, which builds atlas.js and compares it with the
  // committed one, so that atlas.js changes with it
  assert.ok(jobsFor(['atlas/web/atlas.js']).includes('outliner-react-e2e'));
  assert.ok(jobsFor(['atlas/web/atlas.ts']).includes('atlas'));
});

// atlas.jsは、atlas.tsからtscで作り、コミットする。atlasのジョブは、作り直して、型の誤りと、コミットされたatlas.jsとの違いで失敗する。Nodeのテストは、作り直したatlas.jsで回る（#1355）。
test('the atlas job builds atlas.js from atlas.ts and fails when it differs from the committed one', () => {
  const runs = JOBS.atlas.steps.map((s) => `${s.cwd ?? ''}: ${s.run}`);
  const build = runs.indexOf('atlas/web: npm run build');
  assert.ok(runs.indexOf('atlas/web: npm ci') < build && build >= 0);
  assert.ok(runs.indexOf(': git diff --exit-code -- web/atlas.js') > build);
  assert.ok(runs.indexOf(': node --test "web/*.test.mjs"') > build);
  // The build stops at a type error, and writes nothing then
  const config = read('atlas/web/tsconfig.json');
  assert.match(config, /"strict": true/);
  assert.match(config, /"noEmitOnError": true/);
  assert.ok(jobsFor(['atlas/web/atlas.ts']).includes('atlas'));
});

// C#のテストのプロジェクトは、9割未満で失敗し、了解した範囲を測る。
test('each c# test project fails under the floor and measures the agreed files', () => {
  for (const [project, measured] of Object.entries(DOTNET)) {
    const sorted = (commands) => commands.map((options) => [...options].sort());
    assert.deepEqual(sorted(coverletOptions(project)), sorted(measured), project);
  }
});

// CIは、検証の一覧のジョブをすべて回し、一覧にないジョブは回さない。
test('the CI runs every job of the list', () => {
  const ci = read('.github/workflows/ci.yml');
  const named = [...ci.matchAll(/node scripts\/checks\.mjs run ([\w-]+)/g)].map((m) => m[1]);
  const matrix = rustWorkspaces(ci);
  assert.ok(ci.includes('node scripts/checks.mjs run ${{ matrix.workspace }}'));
  assert.deepEqual([...named, ...matrix].sort(), Object.keys(JOBS).sort());
});

// betaのジョブは、今はない。outliner-iosのフラグは、ADR 100で外した（#1481）。フラグを足すには、開発者の了解とADRが要る（ADR 092）。
test('no job is beta', () => {
  const beta = Object.keys(JOBS).filter((name) => JOBS[name].beta !== undefined);
  assert.deepEqual(beta, BETA);
  for (const name of beta) assert.equal(JOBS[name].beta, true, name);
});

// outliner-iosは、ほかのジョブと同じく、modules、uses、依存で選ばれる。選ばれれば、コアを出すジョブも一緒に回る（ADR 100、#1481）。
test('outliner-ios is picked like any other job, with the jobs that publish for it', () => {
  const bridge = 'client/libs/client-shell-embedded/src/lib.rs';
  const expected = ['guard', 'client', 'client-native-bridge-apple', 'client-shell-embedded-apple', 'outliner-ios', 'client-native-bridge-android', 'client-shell-embedded-android', 'outliner-android'];
  assert.deepEqual(jobsFor([bridge]), Object.keys(JOBS).filter((name) => expected.includes(name)));
  assert.equal(jobsFor([bridge]).length, expected.length);
  const own = 'client/apps/native-app/outliner-ios/Sources/Shell/Shell.swift';
  for (const file of [bridge, own, 'client/apps/native-app/swift-shared/Package.swift', 'scripts/checks.mjs']) {
    const picked = jobsFor([file]);
    for (const name of ['outliner-ios', 'client-native-bridge-apple', 'client-shell-embedded-apple']) assert.ok(picked.includes(name), `${file}: ${name}`);
    assert.deepEqual(betaLeftOut([file]), [], file);
  }
  assert.ok(!jobsFor(['client/apps/web-app/todo/src/main.tsx']).includes('outliner-ios'));
});

// betaのジョブの定義と段は残り、手で回せる（ADR 092）。
test('a beta job keeps its steps, and runs by hand', async () => {
  for (const name of BETA) assert.ok(JOBS[name].steps.length > 0, name);
  JOBS['test-beta'] = { dir: '.', beta: true, modules: ['test-beta'], steps: [{ run: 'node -e "process.exit(3)"' }] };
  try {
    assert.deepEqual(jobsFor(['test-beta/a.txt']), ['guard']);
    assert.deepEqual(betaLeftOut(['test-beta/a.txt']), ['test-beta']);
    assert.notEqual((await runJob('test-beta', { log: () => {} })).failed, undefined);
  } finally {
    delete JOBS['test-beta'];
  }
});

// ジョブを選ぶコマンドは、betaのために外したジョブを、1行で知らせる。黙って外すと、通ったと取られるためである。
// 知らせは標準エラーに出す。CIのplanは、標準出力をジョブの一覧として読む（ADR 092）。
// 今はbetaのジョブがないので、何も知らせない（#1481）。
test('the jobs command tells in one line on stderr which jobs it left out as beta, and nothing when none is', () => {
  const jobs = (...files) => spawnSync(process.execPath, [join(ROOT, 'scripts', 'checks.mjs'), 'jobs', ...files], { encoding: 'utf8' });
  const core = jobs('client/libs/client-shell-embedded/src/lib.rs');
  assert.equal(core.status, 0);
  assert.deepEqual(core.stdout.trim().split('\n'), jobsFor(['client/libs/client-shell-embedded/src/lib.rs']));
  assert.deepEqual(BETA, []);
  assert.equal(core.stderr, '');
  assert.equal(jobs('client/apps/web-app/todo/src/main.tsx').stderr, '');
});

// PRの前のフックが、Claude Codeの設定にある。
test('the hook before a pull request is set', () => {
  const { hooks } = JSON.parse(read('.claude/settings.json'));
  const entry = hooks.PreToolUse.find((h) => h.matcher === 'Bash|PowerShell');
  assert.ok(entry);
  assert.ok(entry.hooks.some((h) => h.type === 'command' && h.command.includes('.claude/hooks/verify-before-pr.mjs')));
});

// PRの前のフックが落ちても、時間切れになっても、Claude Codeはコマンドを止める（`onFailure: "block"`）。フックの持ち時間は、設定の時間切れより短い。持ち時間で、フックが自分で止める答えを出すためである（#1819）。
test('the hook before a pull request blocks the command when it fails, and its deadline comes before the timeout of its setting', () => {
  const { hooks } = JSON.parse(read('.claude/settings.json'));
  const handler = hooks.PreToolUse.find((h) => h.matcher === 'Bash|PowerShell').hooks.find((h) => h.command.includes('.claude/hooks/verify-before-pr.mjs'));
  assert.equal(handler.onFailure, 'block');
  const deadline = Number(read('.claude/hooks/verify-before-pr.mjs').match(/process\.env\.PETA_VERIFY_DEADLINE \|\| (\d+)/)?.[1]);
  assert.ok(deadline > 0, 'the hook has a deadline');
  assert.ok(deadline < handler.timeout, `the deadline ${deadline} s is shorter than the timeout ${handler.timeout} s`);
});

// Markdownのファイルも、ほかのファイルと同じにジョブを回す。テストのデータかもしれない。
// 例外は、開発者が決めたdocs/の下と、不採用のADR 114とADR 116の道具（tools/sync-probe、tools/sync-model）だけである。
test('a markdown file touches the jobs of its folder, except under docs and in the tools of the rejected adrs', () => {
  assert.deepEqual(jobsFor(['journal/journal-core/tests/data/page.md']).sort(), jobsFor(['journal/journal-core/src/lib.rs']).sort());
  assert.ok(jobsFor(['README.md']).includes('guard'));
  assert.deepEqual(jobsFor(['docs/plans.md', 'docs/verification.html', 'docs/adr/adr-001.md']), []);
  // The tools of the rejected ADR 114 and ADR 116: no job checks them (the developer decided, 2026-12-07)
  assert.deepEqual(jobsFor(['tools/sync-probe/src/main.rs', 'tools/sync-probe/README.md', 'tools/sync-model/tests/moves.rs', 'tools/sync-model/Cargo.toml']), []);
  assert.ok(jobsFor(['docs/plans.md', 'scripts/checks.mjs']).includes('guard'));
});

// 手元で飛ばしてよいのは、ほかのOSの段だけである。環境変数のない段は、手元でも失敗する。
test('only a step for another os is skipped on a developer machine', async () => {
  const other = process.platform === 'win32' ? 'darwin' : 'win32';
  const quiet = { log: () => {} };
  JOBS['test-other-os'] = { dir: '.', modules: [], steps: [{ os: other, run: 'never' }] };
  JOBS['test-no-variable'] = { dir: '.', modules: [], steps: [{ needs: ['PETA_NO_SUCH_VARIABLE'], run: 'never' }] };
  try {
    const skipped = await runJob('test-other-os', quiet);
    assert.equal(skipped.failed, undefined);
    assert.equal(skipped.skipped.length, 1);
    assert.equal((await runJob('test-other-os', { ...quiet, strict: true })).failed.step, 'never');
    assert.equal((await runJob('test-no-variable', quiet)).failed.step, 'never');
  } finally {
    delete JOBS['test-other-os'];
    delete JOBS['test-no-variable'];
  }
});

// 画面に触れる段は、screen: falseのとき（フック）だけ飛ばす。手で回したときとCIでは回す（ADR 086）。
test('a step on the screen is skipped only when the screen is not to be touched', async () => {
  const quiet = { log: () => {} };
  JOBS['test-screen'] = { dir: '.', modules: [], steps: [{ screen: true, run: 'node -e "process.exit(3)"' }] };
  try {
    const hook = await runJob('test-screen', { ...quiet, screen: false });
    assert.equal(hook.failed, undefined);
    assert.deepEqual(
      hook.skipped.map((s) => s.step),
      ['node -e "process.exit(3)"'],
    );
    assert.notEqual((await runJob('test-screen', quiet)).failed, undefined);
    assert.notEqual((await runJob('test-screen', { ...quiet, strict: true })).failed, undefined);
  } finally {
    delete JOBS['test-screen'];
  }
});

// 画面に触れる段は、stickies-winのカバレッジの段だけである（開発者が決めた、ADR 086）。
test('only the coverage step of stickies-win touches the screen', () => {
  const screen = Object.entries(JOBS).flatMap(([job, { steps }]) => steps.filter((s) => s.screen).map((s) => `${job}: ${s.run}`));
  assert.deepEqual(screen, ['stickies-win: dotnet build -t:Coverage']);
});

// CIだけが回す段は、screen: falseのとき（フック）だけ飛ばす。手で回したときとCIでは回す（開発者が決めた、2026-11-28）。
test('a step for the ci only is skipped only by the hook', async () => {
  const quiet = { log: () => {} };
  JOBS['test-ci-only'] = { dir: '.', modules: [], steps: [{ ciOnly: true, run: 'node -e "process.exit(3)"' }] };
  try {
    const hook = await runJob('test-ci-only', { ...quiet, screen: false });
    assert.equal(hook.failed, undefined);
    assert.deepEqual(
      hook.skipped.map((s) => s.step),
      ['node -e "process.exit(3)"'],
    );
    assert.notEqual((await runJob('test-ci-only', quiet)).failed, undefined);
    assert.notEqual((await runJob('test-ci-only', { ...quiet, strict: true })).failed, undefined);
  } finally {
    delete JOBS['test-ci-only'];
  }
});

// CIだけが回す段は、次の段だけである。フックは、これらをCIに任せる。CIは、手元の機械より速く回すためである。
// - journalとclientのカバレッジの段、emacs-e2eのカバレッジの段、outliner-react-e2eのすべての段（開発者が決めた、2026-11-29、#1343）。
//   カバレッジの段は、同じテストをもう一度、数えながら回す。整形、clippy、テストの段は、フックに残る。atlasのカバレッジの段も残る。
// - outliner-androidの5つの段（開発者が決めた、2026-11-29、#1342）。
//   そのカバレッジの3つの段は、エミュレーターで画面のテストを回すので、フックには重い（開発者が決めた、2026-11-28、#1205）。
//   CIでは、作る段、シャードごとに端末のテストを回す段、まとめて9割を見る段が、それぞれのジョブで回る（#1333）。
//   outliner-androidがソースからブリッジを作っていた段は、client-native-bridge-androidの公開の段になった（#1495）。
// - outliner-iosの、シミュレーターでテストを回す段と、そのカバレッジをまとめる段（開発者が決めた、2026-12-04、#1586）。
//   シャードを1つの段で回すと15〜20分かかり、フックには重い。整形、生成、テストのビルド、swift-sharedのテストは、フックに残る。
test('only the steps that the developer agreed to leave to the ci are for the ci only', () => {
  const ciOnly = Object.entries(JOBS).flatMap(([job, { steps }]) => steps.filter((s) => s.ciOnly).map((s) => `${job}: ${s.run}`));
  assert.deepEqual(ciOnly, [
    'journal: cargo cov --summary-only',
    'client: cargo cov --summary-only',
    'emacs-e2e: node coverage.mjs',
    'outliner-react-e2e: cargo build --release',
    'outliner-react-e2e: npm ci',
    'outliner-react-e2e: npm ci',
    'outliner-react-e2e: npx playwright install chromium',
    'outliner-react-e2e: npm run e2e',
    // The coverage of atlas.js counts what the e2e tests ran, so it goes with them (#1310)
    'outliner-react-e2e: node atlas-coverage.mjs',
    'outliner-ios-shard: ./coverage.sh shard',
    'outliner-ios-coverage: ./coverage.sh report',
    'client-native-bridge-android: rm -rf dist/android',
    'client-native-bridge-android: cargo run -q -p client-native-bridge --features facet_typegen --bin codegen -- kotlin dist/android',
    'client-shell-embedded-android: rm -rf dist/android',
    'client-shell-embedded-android: ./pack-android.sh',
    'outliner-android: ./generate.sh',
    'outliner-android: ./gradlew ktfmtCheck',
    'outliner-android: node coverage.mjs build',
    'outliner-android-device: node coverage.mjs device',
    'outliner-android-coverage: node coverage.mjs report',
  ]);
  const kept = (job) => JOBS[job].steps.filter((s) => !s.ciOnly && !s.screen).map((s) => s.run);
  assert.deepEqual(kept('outliner-ios'), [
    './generate.sh',
    './swift-format.sh --check',
    'node --test shards.test.mjs',
    './coverage.sh build',
    'swift test',
  ]);
});

// The methods that read the time of the system, which journal/clippy.toml disallows (ADR 106, #1668)
const CLOCK_READS = [
  'chrono::Local::now',
  'chrono::Utc::now',
  'std::time::Instant::now',
  'std::time::SystemTime::now',
  'tokio::time::Instant::now',
];

// The paths of the `disallowed-methods` of a clippy.toml, sorted. Reads the one array as data: a
// line that is a comment counts for nothing, and neither does a path under another key
function disallowedMethods(toml) {
  const lines = toml.split(/\r?\n/).filter((line) => !line.trimStart().startsWith('#'));
  const start = lines.findIndex((line) => /^disallowed-methods\s*=\s*\[/.test(line));
  if (start < 0) return [];
  const paths = [];
  for (const line of lines.slice(start)) {
    const path = line.match(/\bpath\s*=\s*"([^"]+)"/);
    if (path) paths.push(path[1]);
    // The array ends at the `]` outside a table and a string
    if (/\]\s*$/.test(line.replace(/"[^"]*"/g, '').replace(/\{[^}]*\}/g, ''))) break;
  }
  return paths.sort();
}

const CLIPPY_TOML = [
  '# a comment',
  'disallowed-methods = [',
  ...CLOCK_READS.map((method) => `    { path = "${method}", reason = "read the Clock # not a comment" },`),
  ']',
].join('\n');

// journalのclippyは、時計を直接読む呼び出し（journal/clippy.tomlのdisallowed-methods）を、警告でなくエラーにする。clippyは警告では落ちないからである（ADR 106、#1668）。
test('the lint of the journal job fails on a method that journal/clippy.toml disallows', () => {
  const clippy = JOBS.journal.steps.map((s) => s.run).filter((run) => run.startsWith('cargo clippy'));
  assert.deepEqual(clippy, ['cargo clippy --all-targets --workspace -- -D clippy::disallowed_methods']);
  assert.deepEqual(disallowedMethods(read('journal/clippy.toml')), CLOCK_READS);
});

// The Rust files under the `src` folders of the crates of journal. Only the path under `root`
// counts: a folder above the repository may be named `src` too
function journalSources(dir = join(ROOT, 'journal'), root = ROOT) {
  return readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) return entry.name === 'target' ? [] : journalSources(path, root);
    return /[/\\]src[/\\]/.test(relative(root, path)) && path.endsWith('.rs') ? [path] : [];
  });
}

// An attribute for a whole crate or module (`#![allow(...)]`) that allows the lint
const allowsForAll = (source) => /#!\[allow\([^\]]*disallowed_methods/.test(source);

// journalのクレートの本体は、時計を直接読むことを、クレートやモジュールの全体では許さない。許すのは、理由を書いた1か所ずつである。
test('no crate or module of journal allows the disallowed methods as a whole', () => {
  const sources = journalSources();
  assert.ok(sources.length > 50, `${sources.length} files`);
  assert.deepEqual(sources.filter((path) => allowsForAll(readFileSync(path, 'utf8'))), []);
});

// クレートの本体を探すとき、リポジトリの上のフォルダの名前は見ない。上に`src`という名前のフォルダがあっても、`examples`のファイルは本体にならない。
test('the sources of journal are found by their path under the repository only', () => {
  const root = join(tempFolder('peta-sources-'), 'src', 'repo');
  for (const file of ['journal/core/src/lib.rs', 'journal/core/examples/bench.rs']) {
    mkdirSync(dirname(join(root, file)), { recursive: true });
    writeFileSync(join(root, file), '');
  }
  assert.deepEqual(journalSources(join(root, 'journal'), root), [join(root, 'journal/core/src/lib.rs')]);
});

// 全体を許す属性は、何行に分けて書いても見つかる。1か所を許す属性は、当たらない。
test('an attribute that allows the disallowed methods for a whole crate is found', () => {
  assert.ok(allowsForAll('#![allow(clippy::disallowed_methods)]'));
  assert.ok(allowsForAll('#![allow(\n    dead_code,\n    clippy::disallowed_methods,\n    reason = "x"\n)]'));
  assert.ok(!allowsForAll('#[allow(clippy::disallowed_methods, reason = "x")]\nfn f() {}'));
  assert.ok(!allowsForAll('#![allow(dead_code)]\n#[allow(clippy::disallowed_methods)]\nfn f() {}'));
});

// clippy.tomlから読むのは、disallowed-methodsの配列にある、コメントでないpathだけである。
test('the methods a clippy.toml disallows are read from its array', () => {
  assert.deepEqual(disallowedMethods(CLIPPY_TOML), CLOCK_READS);
});

// コメントにした行のメソッドは、止められていない。
test('a method on a line commented out is not disallowed', () => {
  const toml = CLIPPY_TOML.replace('    { path = "chrono::Utc::now"', '#   { path = "chrono::Utc::now"');
  assert.deepEqual(disallowedMethods(toml), CLOCK_READS.filter((method) => method !== 'chrono::Utc::now'));
});

// 配列の名前が違えば、何も止められていない。
test('no method is disallowed under another key', () => {
  assert.deepEqual(disallowedMethods(CLIPPY_TOML.replace('disallowed-methods', 'disallowed-method')), []);
});

// 行を消したメソッドは、止められていない。
test('a method taken out of the array is not disallowed', () => {
  const toml = CLIPPY_TOML.split('\n').filter((line) => !line.includes('std::time::Instant::now')).join('\n');
  assert.deepEqual(disallowedMethods(toml), CLOCK_READS.filter((method) => method !== 'std::time::Instant::now'));
});

// 配列のあとの別の設定にあるpathは、止めるメソッドではない。
test('a path after the array is not a disallowed method', () => {
  const toml = `${CLIPPY_TOML}\ndisallowed-types = [\n    { path = "std::time::Extra" },\n]`;
  assert.deepEqual(disallowedMethods(toml), CLOCK_READS);
});

// フックは、journalとclientで、整形、clippy、テストの段を今までどおり回す。emacs-e2eでは、ビルドとe2eのテストを回す。atlasでは、カバレッジの段も回す（#1343）。
test('the hook keeps the format, the lint and the tests of the rust jobs, and the builds and the tests of emacs-e2e', () => {
  const kept = (job) => JOBS[job].steps.filter((s) => !s.ciOnly && !s.screen).map((s) => s.run);
  assert.deepEqual(kept('journal'), [
    'cargo fmt --check',
    'cargo clippy --all-targets --workspace -- -D clippy::disallowed_methods',
    'cargo test --workspace',
    'cargo test -p journal-core --no-default-features',
  ]);
  assert.deepEqual(kept('client').slice(0, 3), ['cargo fmt --check', 'cargo clippy --all-targets --workspace', 'cargo test --workspace']);
  assert.equal(kept('client').length, JOBS.client.steps.length - 1);
  assert.deepEqual(kept('emacs-e2e'), [
    'cargo build -p journal-server',
    '"$PETA_EMACS" -Q --batch -L lisp -L lisp/test -l lisp/test/peta-journal-e2e.el -f ert-run-tests-batch-and-exit',
  ]);
  assert.deepEqual(kept('atlas'), JOBS.atlas.steps.map((s) => s.run));
  assert.ok(kept('atlas').includes('cargo cov --summary-only'));
  for (const job of ['guard', 'todo', 'outliner-react', 'memoview-win']) {
    assert.deepEqual(JOBS[job].steps.filter((s) => s.ciOnly), [], job);
  }
});

// CIに任せた段の知らせは、どの段にも当てはまる文である。重いからとは限らず、CIのほうが速いからでもある（#1343）。
test('the notice of a step left to the ci tells that the ci runs it, whatever the reason', async () => {
  JOBS['test-ci-only'] = { dir: '.', modules: [], steps: [{ ciOnly: true, run: 'node -e "process.exit(3)"' }] };
  try {
    const hook = await runJob('test-ci-only', { log: () => {}, screen: false });
    assert.deepEqual(
      hook.skipped.map((s) => s.why),
      ['CIが回すので、フックは回さない'],
    );
  } finally {
    delete JOBS['test-ci-only'];
  }
});

// フックがoutliner-androidで回す段は、coverage.mjsのテストだけである。数秒で済み、端末が要らない。ほかの段は、CIだけが回す（開発者が決めた、2026-11-29、#1342）。
// JVMのテストと、アプリと画面のテストのビルドは、CIだけが回すカバレッジの作る段が行う。同じことをする段は、ほかに持たない。
test('the hook runs only the test of coverage.mjs for outliner-android, and the ci-only build step runs the jvm tests and builds', () => {
  const job = JOBS['outliner-android'];
  const steps = [job, ...job.then.map((part) => JOBS[part])].flatMap((owner) => owner.steps);
  assert.deepEqual(
    steps.filter((s) => !s.ciOnly && !s.screen),
    [{ does: 'tooling', run: 'node --test coverage.test.mjs' }],
  );
  assert.deepEqual(
    steps.map((s) => s.run),
    ['./generate.sh', './gradlew ktfmtCheck', 'node --test coverage.test.mjs', 'node coverage.mjs build', 'node coverage.mjs device', 'node coverage.mjs report'],
  );
  // The build of the coverage runs the tests of the JVM, and builds the app and its tests for the device
  assert.match(read('client/apps/native-app/outliner-android/coverage.mjs'), /gradle\(\[':app:coverageBuild'/);
  assert.match(
    read('client/apps/native-app/outliner-android/app/build.gradle.kts'),
    /tasks\.register\("coverageBuild"\) \{[^}]*\n {4}dependsOn\("testDebugUnitTest", "assembleDebug", "assembleDebugAndroidTest"\)\n\}/,
  );
});

// 段に書けるのは、段を回す側が読む値だけである。読まれない印（消した`hookOnly`など）の付いた段は、印が効かないまま、どこでも回る（#1342）。
test('a step has only the values that the runner reads', () => {
  const known = ['does', 'run', 'os', 'cwd', 'needs', 'programs', 'env', 'screen', 'ciOnly', 'publish'];
  for (const [job, { steps }] of Object.entries(JOBS)) {
    for (const step of steps) {
      assert.deepEqual(
        Object.keys(step).filter((key) => !known.includes(key)),
        [],
        `${job}: ${step.run}`,
      );
    }
  }
});

// 段の出力は、段が終わるのを待たずに、出たそばからログに渡る。開発者が進み具合を見られるようにするため。
test('the output of a step reaches the log while the step runs', async () => {
  const dir = tempFolder('peta-stream-');
  const script = join(dir, 'slow.mjs');
  writeFileSync(script, "console.log('first'); setTimeout(() => console.log('second'), 1500);\n");
  JOBS['test-slow'] = { dir: '.', modules: [], steps: [{ run: `node "${script}"` }] };
  try {
    let firstAt;
    const result = await runJob('test-slow', {
      log: (s) => {
        if (firstAt === undefined && s.includes('first')) firstAt = Date.now();
      },
    });
    const endedAt = Date.now();
    assert.equal(result.failed, undefined);
    assert.ok(endedAt - firstAt >= 1000, `the first line came ${endedAt - firstAt}ms before the end`);
  } finally {
    delete JOBS['test-slow'];
  }
});

// フックのログは、HEADのコミットの名前で、Gitの共通のフォルダーの下に置く。ワークツリーでも同じ場所になる。
test('the log of the hook is named by the commit at HEAD, in the common folder of git', () => {
  const git = (...args) => execFileSync('git', args, { cwd: ROOT, encoding: 'utf8' }).trim();
  const common = resolve(ROOT, git('rev-parse', '--git-common-dir'));
  assert.equal(logFileFor(ROOT), join(common, 'peta-verify', `${git('rev-parse', 'HEAD')}.log`));
});

// 落ちた段は、その出力の終わりを添えて知らせる。
test('a failed step tells the end of its output', async () => {
  JOBS['test-fails'] = { dir: '.', modules: [], steps: [{ run: 'node -e "console.log(41); process.exit(3)"' }] };
  try {
    const { failed } = await runJob('test-fails', { log: () => {} });
    assert.match(failed.tail, /41/);
  } finally {
    delete JOBS['test-fails'];
  }
});

// A machine of another OS that runs a job by its own list, and answers with `answer`
function otherMachine(platform, answer) {
  const ran = [];
  return { ran, remote: { platform, runJob: (name) => (ran.push(name), answer) } };
}

// ほかのOSの段は、そのOSの機械があれば、ジョブごとそこで回す。そこでも飛んだ段だけが、飛ばした段に残る。
test('a step for another os runs with its job on a machine of that os', async () => {
  const quiet = { log: () => {} };
  JOBS['test-two-oses'] = {
    dir: '.',
    modules: [],
    steps: [
      { os: 'far', run: 'far only' },
      { os: 'nowhere', run: 'nowhere only' },
    ],
  };
  try {
    const { ran, remote } = otherMachine('far', { failed: undefined, skipped: [{ step: 'nowhere only', why: 'no' }] });
    const result = await runJob('test-two-oses', { ...quiet, remote });
    assert.deepEqual(ran, ['test-two-oses']);
    assert.equal(result.failed, undefined);
    assert.deepEqual(result.remote, ['far only']);
    assert.deepEqual(
      result.skipped.map((s) => s.step),
      ['nowhere only'],
    );
  } finally {
    delete JOBS['test-two-oses'];
  }
});

// ほかのOSの機械で段が落ちたら、ジョブも落ちる。
test('a step that fails on the machine of another os fails the job', async () => {
  const quiet = { log: () => {} };
  JOBS['test-far'] = { dir: '.', modules: [], steps: [{ os: 'far', run: 'far only' }] };
  try {
    const { remote } = otherMachine('far', { failed: { step: 'far only', tail: 'broken' }, skipped: [] });
    const { failed } = await runJob('test-far', { ...quiet, remote });
    assert.match(failed.step, /far only/);
    assert.equal(failed.tail, 'broken');
  } finally {
    delete JOBS['test-far'];
  }
});

// ほかのOSの機械につながらなければ、機械がないときと同じく飛ばし、そのわけを添える。
test('a step for another os is skipped with the reason when its machine cannot be reached', async () => {
  const quiet = { log: () => {} };
  JOBS['test-far'] = { dir: '.', modules: [], steps: [{ os: 'far', run: 'far only' }] };
  try {
    const { remote } = otherMachine('far', { unreachable: 'away' });
    const result = await runJob('test-far', { ...quiet, remote });
    assert.equal(result.failed, undefined);
    assert.equal(result.skipped.length, 1);
    assert.match(result.skipped[0].why, /away/);
  } finally {
    delete JOBS['test-far'];
  }
});

// ほかのOSの機械は、その機械で回せる段がないジョブでは使わない。
test('a job with no step for the other machine does not use it', async () => {
  const quiet = { log: () => {} };
  JOBS['test-nowhere'] = { dir: '.', modules: [], steps: [{ os: 'nowhere', run: 'nowhere only' }] };
  try {
    const { ran, remote } = otherMachine('far', { failed: undefined, skipped: [] });
    assert.equal((await runJob('test-nowhere', { ...quiet, remote })).skipped.length, 1);
    assert.deepEqual(ran, []);
  } finally {
    delete JOBS['test-nowhere'];
  }
});

// The workspaces that the rust job can run, from the plan job of ci.yml
function rustWorkspaces(ci) {
  return JSON.parse(ci.match(/\n {10}RUST: '(\[[^\]]+\])'\n/)[1]);
}

// The OS of each job in the CI, from the runs-on of its block in ci.yml
function ciOses() {
  const RUNNER = { ubuntu: 'linux', windows: 'win32', macos: 'darwin' };
  const oses = {};
  for (const block of read('.github/workflows/ci.yml').split(/\n(?=  [\w-]+:\n)/)) {
    const os = RUNNER[block.match(/runs-on: (\w+)-/)?.[1]];
    const matrix = block.includes('${{ matrix.workspace }}') ? rustWorkspaces(read('.github/workflows/ci.yml')) : [];
    const named = [...block.matchAll(/node scripts\/checks\.mjs run ([\w-]+)/g)].map((m) => m[1]);
    for (const job of [...named, ...matrix]) oses[job] = os;
  }
  return oses;
}

// CIは、PR、PRへのpush、mainへのpushで回る。docs/の下だけの変更でも起動する。
// 起動しないと、mainの保護が求めるチェックが来ず、PRをマージできないためである（開発者が決めた）。
test('the CI runs on pull requests and on pushes to main, also for docs only', () => {
  const ci = read('.github/workflows/ci.yml');
  const on = ci.split('\non:\n')[1].split('\npermissions:')[0];
  assert.match(on, /\n {2}pull_request:\n {2}push:\n {4}branches: \[main\]\n$/);
});

// planのジョブは、フックと同じ決まり（checks.mjsのjobs）で、回すジョブを選ぶ。
// ciのジョブは、ほかのすべてのジョブを待ち、1つでも失敗か中止があれば失敗する。mainの保護が求めるのは、このチェックだけである。
test('the plan job picks the jobs as the hook does, and the ci job waits for every other job', () => {
  const ci = read('.github/workflows/ci.yml');
  const ids = [...ci.split('\njobs:\n')[1].matchAll(/^ {2}([\w-]+):$/gm)].map((m) => m[1]);
  assert.match(ci, /\| xargs -0 node scripts\/checks\.mjs jobs \|/);
  const needs = ci
    .match(/\n {2}ci:\n {4}if: always\(\)\n {4}needs: \[([^\]]+)\]/)[1]
    .split(',')
    .map((s) => s.trim());
  assert.deepEqual(needs.sort(), ids.filter((id) => id !== 'ci' && id !== 'issues').sort());
  assert.match(
    ci,
    /\n {6}- if: contains\(needs\.\*\.result, 'failure'\) \|\| contains\(needs\.\*\.result, 'cancelled'\)\n {8}run: exit 1\n/,
  );
});

// 手で起こすときは、OSごとに回すかを選べる。既定はすべてのOSを回す（開発者が決めた。publicのリポジトリでは、macOSも無料である）。
// ほかのジョブは、planが選んだときだけ回る。guardは毎回回る。ios_onlyのときは、outliner-iosと、そのためにdist/を出すジョブだけが回る。
// outliner-iosは、ほかのジョブと同じくplanが選んだときにも回る（#1481）。betaのジョブがあれば、手で起こしたios_onlyのときにだけ回る（ADR 092）。
test('the CI runs the jobs that the plan picks, each os when asked, outliner-ios also by hand with ios_only, and the guard every time', () => {
  const ci = read('.github/workflows/ci.yml');
  const INPUT = { linux: 'linux', win32: 'windows', darwin: 'macos' };
  const defaults = Object.fromEntries(
    [...ci.matchAll(/\n {6}(\w+):\n {8}description: [^\n]*\n {8}type: boolean\n {8}default: (true|false)(?=\n)/g)].map((m) => [m[1], m[2]]),
  );
  assert.deepEqual(defaults, { linux: 'true', windows: 'true', macos: 'true', ios_only: 'false' });
  const UNPICKED = { plan: undefined, guard: undefined, ci: 'always()', issues: "always() && github.event_name == 'push' && github.ref == 'refs/heads/main'" };
  // A job that goes on with the checks of another (`then`) waits for it, and for the parts before
  // it. It runs when that job is picked, and is skipped when that job is (#1333)
  const PARTS = {
    'outliner-ios-shard': ['plan', 'outliner-ios'],
    'outliner-ios-coverage': ['plan', 'outliner-ios', 'outliner-ios-shard'],
    'outliner-android-device': ['plan', 'outliner-android'],
    'outliner-android-coverage': ['plan', 'outliner-android', 'outliner-android-device'],
  };
  assert.deepEqual(Object.keys(PARTS), Object.values(JOBS).flatMap((job) => job.then ?? []));
  const parent = (name) => Object.keys(JOBS).find((job) => JOBS[job].then?.includes(name));
  for (const block of ci.split('\njobs:\n')[1].split(/\n(?=  [\w-]+:\n)/)) {
    const name = block.match(/^ {2}([\w-]+):$/m)?.[1];
    if (!name) continue; // a comment before the first job
    const cond = block.match(/\n {4}if: (.*)/)?.[1];
    if (name in UNPICKED) {
      assert.equal(cond, UNPICKED[name], name);
      continue;
    }
    const input = INPUT[{ ubuntu: 'linux', windows: 'win32', macos: 'darwin' }[block.match(/runs-on: (\w+)-/)[1]]];
    const picked = name === 'rust' ? `needs.plan.outputs.rust != '[]'` : `contains(fromJSON(needs.plan.outputs.jobs), '${PARTS[name] ? parent(name) : name}')`;
    // outliner-ios and the jobs that publish for it run when the plan picks them, and by hand with
    // ios_only (ADR 101, #1481). No job is beta, which would run only with ios_only (ADR 092)
    assert.deepEqual(BETA, []);
    const iosOnly = `github.event_name == 'workflow_dispatch' && inputs.ios_only`;
    const normal = `${picked} && (github.event_name != 'workflow_dispatch' || inputs.${input}) && !inputs.ios_only`;
    const expected = name === 'outliner-ios' || parent(name) === 'outliner-ios' || publishersOf('outliner-ios').includes(name) ? `(${normal}) || (${iosOnly})` : normal;
    assert.equal(cond, expected, name);
    // A job that needs the dist/ of another module waits for the job that publishes it (ADR 101)
    const publishers = JOBS[name] ? publishersOf(name) : [];
    const before = PARTS[name] ?? (publishers.length > 0 ? ['plan', ...publishers] : undefined);
    assert.match(block, before ? new RegExp(`\\n {4}needs: \\[${before.join(', ')}\\]\\n`) : /\n {4}needs: plan\n/, name);
  }
});

// 手で起こすときのrepeatは、stickies-winの画面のテストを、検証のあとに何度も回して、時々落ちる割合を測る（#1301）。
// stickies-winの検証は、repeatがあってもなくても、いつも回る。繰り返しの段は、手で起こしてrepeatを渡したときだけ回り、
// 検証と同じくcoverletの下で回す。ジョブは、repeatのときだけrepeat_jobsの数に分かれ、ふだんは1つである。
test('repeat runs screen tests of stickies-win many times by hand, after its checks, which always run', () => {
  const ci = read('.github/workflows/ci.yml');
  const job = ci.split('\njobs:\n')[1].split(/\n(?=  [\w-]+:\n)/).find((block) => block.startsWith('  stickies-win:\n'));
  assert.match(
    job,
    /\n {6}matrix:\n {8}shard: \$\{\{ fromJSON\(github\.event_name == 'workflow_dispatch' && inputs\.repeat != '' && inputs\.repeat_jobs \|\| '\[1\]'\) \}\}\n/,
  );
  const steps = job.split('\n    steps:\n')[1].split(/\n(?= {6}- )/);
  const checks = steps.findIndex((step) => step.split('\n')[0] === '      - run: node scripts/checks.mjs run stickies-win');
  assert.ok(checks >= 0, 'the checks of stickies-win run with no condition');
  const repeat = steps.findIndex((step) => /\n {8}run: pwsh [^\n]*repeat\.ps1/.test(step));
  assert.ok(repeat > checks, 'the repeated runs come after the checks');
  assert.match(steps[repeat], /^ {6}- if: github\.event_name == 'workflow_dispatch' && inputs\.repeat != ''\n/);
  assert.match(steps[repeat], / -Covered'(\n|$)/);
  assert.deepEqual(
    steps.filter((step) => /^ {6}- if: /.test(step)).length,
    1,
    'no other step of the job has a condition',
  );
});

// CIのclientとemacs-e2eのジョブは、同じアクションでEmacsを入れ、31であることを確かめてから、検証を回す。
// まずストアから入れ、ストアが10秒で答えないか、120秒で入れ終わらないか、途中で落ちたときは、キャッシュのsnapから入れる。
// キャッシュは、mainだけが週に1回取って置く。ストアもキャッシュもなければ、ジョブは失敗する。Emacsなしで通ることはない（#1471、#1476）。
test('the client job and the emacs-e2e job install emacs 31 with one action before their checks, and fail without it', () => {
  const USE = 'uses: ./.github/actions/emacs\n';
  const rust = ciJob('rust');
  const e2e = ciJob('emacs-e2e');
  const before = (block, step, check) => {
    assert.ok(block.indexOf(step) >= 0 && block.indexOf(step) < block.indexOf(check), check);
  };
  before(rust, `\n      - if: matrix.workspace == 'client'\n        ${USE}`, 'node scripts/checks.mjs run ${{ matrix.workspace }}');
  before(e2e, `\n      - ${USE}`, 'node scripts/checks.mjs run emacs-e2e');
  for (const block of [rust, e2e]) {
    assert.match(block, /\n {10}PETA_EMACS: emacs\n/);
    assert.doesNotMatch(block, /continue-on-error/);
  }
  // A change of the action runs the jobs that use it, as every job depends on .github/actions/ (ADR 100 (3))
  for (const file of ['.github/actions/emacs/action.yml', '.github/actions/emacs/install.sh']) {
    for (const job of ['client', 'outliner-emacs', 'emacs-e2e']) assert.ok(jobsFor([file]).includes(job), `${file}: ${job}`);
  }
  // The action tries the store, then the cache, then checks the version, and none of these steps
  // has a condition
  const action = read('.github/actions/emacs/action.yml');
  assert.doesNotMatch(action, /continue-on-error/);
  const steps = action.split('\n  steps:\n')[1].split(/\n(?= {4}- )/);
  const store = steps.findIndex((step) => step.includes('run: bash "$GITHUB_ACTION_PATH/install.sh" store\n'));
  const install = steps.findIndex((step) => step.includes('run: bash "$GITHUB_ACTION_PATH/install.sh" cache\n'));
  const check = steps.findIndex((step) =>
    step.includes(`run: emacs --batch --eval '(unless (= emacs-major-version 31) (error "Emacs %s is not 31" emacs-version))'`),
  );
  assert.ok(store >= 0 && install > store && check > install);
  for (const i of [store, install, check]) assert.doesNotMatch(steps[i], /^ {4}(- | {2})if:/m, steps[i]);
  // The cache is read only when the store did not give Emacs, and only main saves it, once a week
  const restore = steps.find((step) => step.includes('id: restore'));
  assert.match(restore, /\n {6}if: steps\.store\.outputs\.installed != 'true'\n/);
  assert.match(steps[install], /\n {8}REFRESH: \$\{\{ github\.ref == 'refs\/heads\/main' \}\}\n/);
  const save = steps.find((step) => step.includes('uses: actions/cache/save@'));
  assert.match(save, /^ {4}- if: steps\.install\.outputs\.fresh == 'true'\n/);
  // The script stops at an error. The store has 10 seconds to answer and 120 seconds to install
  // emacs, and a change that ran out of time is aborted. The files install the emacs snap, and the
  // step fails when neither the store nor a cache gives it
  const script = read('.github/actions/emacs/install.sh');
  assert.match(script, /\nset -euo pipefail\n/);
  assert.match(script, /\n {2}if ! timeout 10 bash -c 'until snap info emacs > \/dev\/null; do sleep 1; done'; then\n/);
  assert.match(script, /\n {2}if timeout 120 snap watch "\$change"; then return 0; fi\n/);
  assert.match(script, /\n {2}sudo snap abort "\$change" \|\| true\n/);
  assert.match(script, /\n {6}sudo snap install "\$1\/\$name\.snap" --classic\n/);
  assert.match(script, /\n {4}if \[ "\$STORE" = true \]; then\n/);
  assert.match(script, /\n {4}else\n {6}echo "::error [^\n]*"\n {6}exit 1\n {4}fi\n/);
});

// The block of a job in ci.yml
function ciJob(name) {
  return read('.github/workflows/ci.yml')
    .split('\njobs:\n')[1]
    .split(/\n(?=  [\w-]+:\n)/)
    .find((block) => block.startsWith(`  ${name}:\n`));
}

// エミュレーターとシステム画像の取得（sdkmanager）が落ちたら、1回だけ取り直す。取り直すのは取得だけで、テストは回し直さない（開発者が決めた、2026-12-04、#1550の案c）。
test('the ci downloads the emulator of outliner-android once more if the download fails, and only the download', () => {
  const ci = read('.github/workflows/ci.yml');
  assert.equal([...ci.matchAll(/sdkmanager"/g)].length, 1);
  const steps = ciJob('outliner-android-device').split(/\n(?= {6}- )/);
  // The step, without the comments of the next step
  const step = steps.find((s) => s.includes('sdkmanager"')).replace(/\n {6}#[^\n]*/g, '');
  assert.match(step, /\n {10}download\(\) \{ echo y \| "\$sdk\/sdkmanager" [^\n]*; \}\n/);
  assert.match(step, /\n {10}download \|\| \{ [^\n]*; download; \}$/);
  assert.equal([...step.matchAll(/\bdownload\b/g)].length, 3);
  assert.doesNotMatch(step, /checks\.mjs|avdmanager|gradle|emulator -|retry|for |while /);
});

// CIは、outliner-androidの端末のテストを4つのシャードに分け、シャードごとのジョブで同時に回す。シャードの番号は0から3までで、欠けも重なりもない（開発者が決めた、2026-11-29、#1333）。
test('the ci runs the tests on the device of outliner-android in shards, a job for each', () => {
  const SHARDS = 4;
  const block = ciJob('outliner-android-device');
  assert.match(block, /\n {6}fail-fast: false\n/);
  const matrix = JSON.parse(block.match(/\n {8}shard: (\[[\d, ]+\])\n/)[1]);
  assert.deepEqual(matrix, [...Array(SHARDS).keys()]);
  assert.match(block, /\n {10}PETA_ANDROID_SHARD: \$\{\{ matrix\.shard \}\}\n {10}PETA_ANDROID_SHARDS: (\d+)\n/);
  assert.equal(Number(block.match(/PETA_ANDROID_SHARDS: (\d+)/)[1]), SHARDS);
});

// CIは、outliner-iosのシミュレーターのテストを5つのシャードに分け、シャードごとのジョブで同時に回す。シャードの番号は0から4までで、欠けも重なりもない（#1524）。
// シャードの数と、それを渡す環境変数は、ジョブの定義にある。手で1つずつ回すシャード（`run outliner-ios-shard --shard <番号>`）も、CIと同じ分け方になる（#1558）。
// シャードは、作るジョブが1回だけ作ったもの（build-for-testing）を、同じ回のアーティファクトで受け取る。カバレッジのジョブは、すべてのシャードの結果を集めてから、9割を見る。
test('the ci runs the tests in the simulator of outliner-ios in shards, a job for each, on what the build job built once', () => {
  const SHARDS = 5;
  assert.deepEqual(JOBS['outliner-ios-shard'].shards, { count: SHARDS, index: 'PETA_IOS_SHARD', of: 'PETA_IOS_SHARDS' });
  const dir = 'client/apps/native-app/outliner-ios';
  const block = ciJob('outliner-ios-shard');
  assert.match(block, /\n {6}fail-fast: false\n/);
  const matrix = JSON.parse(block.match(/\n {8}shard: (\[[\d, ]+\])\n/)[1]);
  assert.deepEqual(matrix, [...Array(SHARDS).keys()]);
  assert.match(block, /\n {10}PETA_IOS_SHARD: \$\{\{ matrix\.shard \}\}\n {10}PETA_IOS_SHARDS: (\d+)\n/);
  assert.equal(Number(block.match(/PETA_IOS_SHARDS: (\d+)/)[1]), SHARDS);
  assert.ok(ciJob('outliner-ios').includes(`          name: outliner-ios-build\n          path: ${dir}/build/products.tar\n          if-no-files-found: error\n`));
  assert.ok(ciJob('outliner-ios').includes(`- run: tar -cf ${dir}/build/products.tar -C ${dir}/build Build/Products\n`));
  // The simulator starts before the build is downloaded
  assert.ok(block.indexOf(`- run: ${dir}/coverage.sh boot\n`) < block.indexOf('name: outliner-ios-build'));
  assert.ok(block.indexOf(`- run: ${dir}/coverage.sh boot\n`) > 0);
  assert.ok(block.includes(`          name: outliner-ios-build\n          path: ${dir}/build\n      - run: tar -xf ${dir}/build/products.tar -C ${dir}/build\n`));
  assert.ok(block.includes(`          name: outliner-ios-shard-\${{ matrix.shard }}\n          path: ${dir}/build/shards\n`));
  // The shards take no cache, and build nothing (ADR 101)
  assert.doesNotMatch(block, /actions\/cache|xcodegen|generate/);
  const coverage = ciJob('outliner-ios-coverage');
  assert.ok(coverage.includes(`          pattern: outliner-ios-shard-*\n          merge-multiple: true\n          path: ${dir}/build/shards\n`));
  assert.deepEqual(JOBS['outliner-ios-shard'].steps.map((s) => s.run), ['./coverage.sh shard']);
  assert.deepEqual(JOBS['outliner-ios-coverage'].steps.map((s) => s.run), ['./coverage.sh report']);
  const steps = JOBS['outliner-ios'].steps.map((s) => s.run);
  assert.ok(steps.includes('./coverage.sh build') && steps.includes('node --test shards.test.mjs'));
  assert.ok(!steps.includes('./coverage.sh'));
});

// シャードは、作るジョブが作ったものを使う。カバレッジのジョブは、作るジョブのクラスとJVMのテストの数と、すべてのシャードの数を集めてから、9割を見る（#1333）。
test('the shards use what the build job built, and the coverage job adds up the counts of the build job and of every shard', () => {
  const app = 'client/apps/native-app/outliner-android/app/build';
  const upload = ciJob('outliner-android').match(/name: outliner-android-build\n {10}path: \|\n((?: {12}.*\n)+)/)[1];
  assert.deepEqual(
    upload.trim().split(/\n\s*/),
    [
      `${app}/outputs/apk/debug/app-debug.apk`,
      `${app}/outputs/apk/androidTest/debug/app-debug-androidTest.apk`,
      `${app}/intermediates/built_in_kotlinc/debug/compileDebugKotlin/classes`,
      `${app}/outputs/unit_test_code_coverage`,
    ],
  );
  const build = `\n {10}name: outliner-android-build\n {10}path: ${app}\n`;
  assert.match(ciJob('outliner-android-device'), new RegExp(build));
  assert.match(ciJob('outliner-android-device'), new RegExp(`name: outliner-android-device-\\$\\{\\{ matrix\\.shard \\}\\}\\n {10}path: ${app}/device-tests\\n`));
  const coverage = ciJob('outliner-android-coverage');
  assert.match(coverage, new RegExp(build));
  assert.match(coverage, new RegExp(`\\n {10}pattern: outliner-android-device-\\*\\n {10}merge-multiple: true\\n {10}path: ${app}/device-tests\\n`));
});

// ひとりで（alone）回すと、続きのジョブ（then）の段は回らず、そのジョブの段だけが回る。重い続きのジョブを、手で1つずつ別の段として回すため（#1558）。
test('a job run alone runs its own steps and not those of the jobs that go on with it', async () => {
  const quiet = { log: () => {} };
  JOBS['test-first'] = { dir: '.', modules: [], then: ['test-then'], steps: [{ run: 'node -e "process.exit(0)"' }] };
  JOBS['test-then'] = { dir: '.', steps: [{ run: 'node -e "process.exit(3)"' }] };
  try {
    const alone = await runJob('test-first', { ...quiet, alone: true });
    assert.equal(alone.failed, undefined);
    assert.deepEqual(alone.skipped, []);
  } finally {
    delete JOBS['test-first'];
    delete JOBS['test-then'];
  }
});

// シャードのあるジョブに番号を渡すと、段は、ジョブの定義にあるシャードの数のうちの、その番号のシャードとして回る。CIのmatrixと同じ分け方で、手で1つずつ回すため（#1558）。
test('a job with shards runs its steps as the shard of the number given, out of the count of its definition', async () => {
  const quiet = { log: () => {} };
  const told = 'node -e "process.exit(process.env.PETA_TEST_SHARD + \'/\' + process.env.PETA_TEST_SHARDS === \'2/3\' ? 0 : 3)"';
  JOBS['test-shards'] = { dir: '.', shards: { count: 3, index: 'PETA_TEST_SHARD', of: 'PETA_TEST_SHARDS' }, steps: [{ run: told }] };
  try {
    assert.equal((await runJob('test-shards', { ...quiet, shard: 2 })).failed, undefined);
    assert.equal((await runJob('test-shards', { ...quiet, shard: 1 })).failed?.step, told);
  } finally {
    delete JOBS['test-shards'];
  }
});

// シャードのないジョブや、シャードの範囲の外の番号には、段を1つも回さずに失敗する。全件のうちの一部を、気づかずに回したことにしないため（#1558）。
test('a shard number for a job without shards, or out of its shards, fails before any step', async () => {
  const quiet = { log: () => {} };
  const step = { run: 'node -e "process.exit(0)"' };
  JOBS['test-shards'] = { dir: '.', shards: { count: 3, index: 'PETA_TEST_SHARD', of: 'PETA_TEST_SHARDS' }, steps: [step] };
  JOBS['test-no-shards'] = { dir: '.', steps: [step] };
  try {
    assert.notEqual((await runJob('test-no-shards', { ...quiet, shard: 0 })).failed, undefined);
    for (const shard of [3, -1, 1.5, Number.NaN]) {
      assert.notEqual((await runJob('test-shards', { ...quiet, shard })).failed, undefined, String(shard));
    }
  } finally {
    delete JOBS['test-shards'];
    delete JOBS['test-no-shards'];
  }
});

// 続きのジョブ（then）の段は、手で回すときとフックでは、そのジョブのあとにこの機械で回る。CIでは、それぞれのジョブで回る。続きのジョブだけが選ばれることはない（#1333）。
test('the steps of the jobs that go on with a job run after its own, here and in the hook, but not in the ci, and nothing picks them alone', async () => {
  const quiet = { log: () => {} };
  JOBS['test-first'] = { dir: '.', modules: [], then: ['test-then'], steps: [{ run: 'node -e "process.exit(0)"' }] };
  JOBS['test-then'] = { dir: '.', steps: [{ ciOnly: true, run: 'node -e "process.exit(3)"' }] };
  try {
    assert.equal((await runJob('test-first', quiet)).failed?.step, 'node -e "process.exit(3)"');
    assert.equal((await runJob('test-first', { ...quiet, strict: true })).failed, undefined);
    const hook = await runJob('test-first', { ...quiet, screen: false });
    assert.equal(hook.failed, undefined);
    assert.deepEqual(
      hook.skipped.map((s) => s.step),
      ['node -e "process.exit(3)"'],
    );
  } finally {
    delete JOBS['test-first'];
    delete JOBS['test-then'];
  }
  for (const file of ['client/apps/native-app/outliner-android/app/src/main/AndroidManifest.xml', 'scripts/checks.mjs']) {
    assert.deepEqual(
      jobsFor([file]).filter((name) => name.startsWith('outliner-android')),
      ['outliner-android'],
      file,
    );
  }
});

// CIのランナーでは、どのジョブのどの段にも、そのOSのコマンドがある。CIで飛ばす段はない。
test('every step of a job has a command on the os of its runner in the CI', () => {
  const oses = ciOses();
  assert.deepEqual(Object.keys(oses).sort(), Object.keys(JOBS).sort());
  for (const [job, os] of Object.entries(oses)) {
    assert.ok(os, `${job}: no runner`);
    for (const step of JOBS[job].steps) assert.ok(commandOf(step, os) !== undefined, `${job} on ${os}: ${JSON.stringify(step.run)}`);
  }
});

// stickies-winのどの段も、Windowsでしか回らない。Macでは回さない（開発者が決めた、#1085）。
test('every step of stickies-win runs on windows only', () => {
  for (const step of JOBS['stickies-win'].steps) {
    assert.notEqual(commandOf(step, 'win32'), undefined, step.run);
    assert.equal(commandOf(step, 'darwin'), undefined, step.run);
  }
});

// stickies-winの2つのテストのプロジェクトは、どちらもx64のプロセスで回る。コアのDLLはx64で、ARM64のWindowsでも、arm64のプロセスでは読めない（#1175）。
test('both test projects of stickies-win run their tests in an x64 process', () => {
  const dir = 'client/apps/native-app/stickies-win';
  for (const project of ['PetaScreens.Tests', 'PetaBorder.Tests']) {
    assert.match(read(`${dir}/${project}/${project}.csproj`), /<RuntimeIdentifier( Condition="[^"]*")?>win-x64<\/RuntimeIdentifier>/, project);
  }
  // coverlet starts the .exe of each project: `dotnet` would start the process of the machine
  const targets = [...read(`${dir}/PetaBorder.Tests/PetaBorder.Tests.csproj`).matchAll(/--target &quot;([^&]*)&quot;/g)];
  assert.deepEqual(
    targets.map((m) => m[1]),
    ['$(ScreensTests).exe', '$(BorderTests).exe'],
  );
});

// コードに、カバレッジの測定から行を外す印がない。
test('no code leaves lines out of the coverage with a comment or an attribute', () => {
  const marks =
    /\b(v8|c8|istanbul) ignore\b|LCOV_EXCL|cfg(_attr)?\((not\()?coverage|coverage\(off\)|coverage_nightly|ExcludeFromCodeCoverage/;
  const files = execFileSync('git', ['ls-files'], { cwd: ROOT, encoding: 'utf8' })
    .split('\n')
    .filter((f) => /\.(rs|ts|tsx|js|mjs|cs|swift|kt|el)$/.test(f) && f !== 'scripts/verification.test.mjs');
  const found = files.filter((f) => marks.test(read(f)));
  assert.deepEqual(found, []);
});

// scripts/のテストは、一時フォルダーをtemp-folder.mjsで作る。自分でmkdtempを呼ぶテストは、フォルダーを消し忘れる。消さないフォルダーが、機械の一時フォルダーを埋めた（#1407）。
test('the tests of scripts/ make their temporary folders with temp-folder.mjs, which removes them', () => {
  const imports = (text) => [...text.matchAll(/^import \{([^}]*)\} from '[^']*';$/gm)].flatMap((m) => m[1].split(',').map((name) => name.trim()));
  const tests = readdirSync(join(ROOT, 'scripts')).filter((name) => name.endsWith('.test.mjs'));
  assert.ok(tests.includes('hook.test.mjs'));
  for (const name of tests) {
    assert.deepEqual(
      imports(read(`scripts/${name}`)).filter((imported) => /^mkdtemp(Sync)?$/.test(imported)),
      [],
      name,
    );
  }
  // What the regular expression above reads: the one way these files import
  assert.deepEqual(imports("import { mkdtempSync, rmSync } from 'node:fs';\nimport { tmpdir } from 'node:os';\n"), ['mkdtempSync', 'rmSync', 'tmpdir']);
});

// The references to the internal implementation of another module that are known, each with the
// issue that removes it (ADR 100, #1482). A module may use, outside its folder, only a library
// crate by a path dependency of Cargo, a package by its root folder, or what another module
// publishes. scripts/internal-dependencies.mjs tells what it reads, and what it cannot see.
// The list only gets shorter: a new line needs the consent of the developer, and an issue that
// removes it. Fix the reference instead.
const KNOWN_INTERNAL_DEPENDENCIES = {};

// The jobs that a change picks on a pull request, and the jobs that are not parts (`then`) nor beta
const PICKABLE = () => Object.keys(JOBS).filter((name) => !JOBS[name].beta && !Object.values(JOBS).some((j) => j.then?.includes(name)));

// ジョブは、確かめるモジュール（modules）と、実行時に依存するAPI（uses）を書く。touchedByとnotTouchedByは、もうない（ADR 100の(2)）。
test('each job names its modules and its uses, and none has touchedBy or notTouchedBy', () => {
  for (const [name, job] of Object.entries(JOBS)) {
    assert.equal(job.touchedBy, undefined, name);
    assert.equal(job.notTouchedBy, undefined, name);
    if (PICKABLE().includes(name) || job.beta) assert.ok(Array.isArray(job.modules), `${name} has no modules`);
    for (const path of [...(job.modules ?? []), ...(job.uses ?? [])]) assert.ok(!path.startsWith('/') && !path.includes('\\'), `${name}: ${path}`);
  }
});

// The modules that no job checks: the tools of the rejected ADR 114 and ADR 116, kept on main only
// to be read (the developer decided, 2026-12-07). They are run by hand
const NO_JOB_MODULES = ['tools/sync-probe', 'tools/sync-model'];

// すべてのモジュールが、1つ以上のジョブのmodulesに入っている（ADR 100の(4)の1）。例外は、不採用のADR 114とADR 116の道具だけである。
test('every module is in the modules of a job', () => {
  const files = execFileSync('git', ['ls-files'], { cwd: ROOT, encoding: 'utf8' }).split('\n').filter(Boolean);
  const listed = new Set(Object.values(JOBS).flatMap((job) => job.modules ?? []));
  const missing = modulesOf(ROOT, files).modules.filter((module) => !listed.has(module) && !NO_JOB_MODULES.includes(module));
  assert.deepEqual(missing, []);
});

// usesとmodulesに書いたものは、すべて実在する。dist/の中は、コミットしないので、そのモジュールのフォルダーが実在し、そこに公開するジョブがあればよい（ADR 100の(4)の4、ADR 101）。
test('every path in uses and modules exists', () => {
  for (const [name, job] of Object.entries(JOBS)) {
    for (const path of job.modules ?? []) assert.ok(existsSync(join(ROOT, path)), `${name}: module ${path}`);
    for (const path of job.uses ?? []) {
      const dist = path.match(/^(.*?)\/dist(\/|$)/);
      if (dist) {
        assert.ok(existsSync(join(ROOT, dist[1])), `${name}: uses ${path}`);
        assert.ok(publishersOf(name).some((p) => JOBS[p].dir === dist[1]), `${name}: nothing publishes ${path}`);
      } else {
        assert.ok(existsSync(join(ROOT, path)), `${name}: uses ${path}`);
      }
    }
  }
});

// モジュールのフォルダーの外を指す実行時の参照は、それを持つモジュールのジョブを選ぶ：usesか、cargo metadataの依存か、そのジョブのmodulesに入っている（ADR 100の(4)の2）。
test('each runtime reference outside a module picks every job of that module when what it points to changes', () => {
  const missed = [];
  for (const { file, to, text } of outsideReferences(ROOT)) {
    // What is in no module of a job, such as rust-toolchain.toml, changes every job or none
    if (moduleOf(to) === undefined) continue;
    // A folder that holds modules, such as the workspace that a script enters to run a tool of
    // the developer, is no one module. A build there names its crate, which the check of internal
    // dependencies reads
    if (Object.values(JOBS).some((job) => (job.modules ?? []).some((m) => m.startsWith(`${to}/`)))) continue;
    const owner = moduleOf(file);
    for (const name of PICKABLE()) {
      if (!JOBS[name].modules.includes(owner) || name === 'guard') continue;
      // The dist/ of a module is made by the job that publishes it, which the uses bring (ADR 101)
      const published = publishersOf(name).some((p) => to === `${JOBS[p].dir}/dist` || to.startsWith(`${JOBS[p].dir}/dist/`));
      if (!selects(name, to) && !published) missed.push(`${name}: ${file}: ${text}`);
    }
  }
  assert.deepEqual(missed, []);
});

// PRでは、変わったファイルが、modules、uses、cargo metadataの依存のクレート、すべてのジョブが依存するもの、のどれかに入るジョブだけを選ぶ（ADR 100の(3)）。
test('a pull request picks a job by its modules, its uses, its crates and what every job depends on', () => {
  // What every job depends on
  for (const file of ['.github/workflows/ci.yml', '.github/actions/emacs/action.yml', '.claude/hooks/verify-before-pr.mjs', 'scripts/checks.mjs', 'rust-toolchain.toml']) {
    assert.deepEqual(jobsFor([file]).filter((n) => PICKABLE().includes(n)).sort(), PICKABLE().sort(), file);
  }
  // The core: the crates that depend on it through a path, and, until the border files of the
  // bridges are committed and compared (ADR 100 (1)), the shells whose bridges depend on it
  const core = jobsFor(['client/libs/client-core/src/app.rs']);
  for (const job of ['client', 'stickies-mac', 'stickies-win', 'outliner-android', 'outliner-react', 'outliner-react-e2e']) {
    assert.ok(core.includes(job), job);
    for (const publisher of publishersOf(job)) assert.ok(core.includes(publisher), `${job}: ${publisher}`);
  }
  // The border of the Emacs shell is committed and compared: a change to the core does not pick it
  assert.ok(!core.includes('emacs-e2e'));
  // The server: its workspace, the crates that depend on it, and the jobs that talk to its REST API
  const server = jobsFor(['journal/journal-server/src/main.rs']);
  for (const job of ['journal', 'client', 'emacs-e2e', 'outliner-react-e2e', 'stickies-win', 'stickies-mac']) assert.ok(server.includes(job), job);
  // journal-core and atlas: the crates that depend on them, and the shells whose bridges do
  const journalCore = jobsFor(['journal/journal-core/src/lib.rs']);
  for (const job of ['journal', 'client', 'outliner-android']) assert.ok(journalCore.includes(job), job);
  assert.ok(!journalCore.includes('stickies-win'));
  const atlas = jobsFor(['atlas/src/lib.rs']);
  for (const job of ['journal', 'atlas', 'client', 'outliner-react']) assert.ok(atlas.includes(job), job);
  // A bridge: the shells that use it, with the jobs that publish for them
  const bridge = jobsFor(['client/libs/client-native-bridge/src/lib.rs']);
  for (const job of ['client', 'stickies-win', 'stickies-mac', 'outliner-android', 'client-native-bridge-csharp', 'client-native-bridge-apple', 'client-native-bridge-android']) {
    assert.ok(bridge.includes(job), job);
  }
  assert.ok(!bridge.includes('outliner-react'));
  assert.ok(jobsFor(['client/libs/client-web-bridge/src/lib.rs']).includes('outliner-react'));
  // A shell: its own jobs, and the client job, whose shell-check reads its sources
  assert.deepEqual(jobsFor(['client/apps/native-app/stickies-win/PetaBorder/Shell.cs']), [
    'guard',
    'client',
    'client-native-bridge-csharp',
    'client-shell-http-csharp',
    'stickies-win',
  ]);
  assert.deepEqual(jobsFor(['client/apps/web-app/todo/src/main.tsx']), ['guard', 'todo']);
  // Only docs
  assert.deepEqual(jobsFor(['docs/plans.md']), []);
  // A file in no module picks only the guard
  assert.deepEqual(jobsFor(['README.md']), ['guard']);
});

// The step of the plan job that writes the files it counts: changedFiles, with the event of the run
// and the head of the pull request (scripts/changed-files.test.mjs)
const PLAN_FILES =
  /\n {10}EVENT: \$\{\{ github\.event_name \}\}\n {10}PR_HEAD: \$\{\{ github\.event\.pull_request\.head\.sha \}\}\n[^]*\n {10}node scripts\/checks\.mjs changed "\$EVENT" "\$PR_HEAD" > "\$RUNNER_TEMP\/files"\n/;

// PRでは、planのジョブは、PR自身が変えたファイルだけから、回すジョブを選ぶ。mainがあとで進んでも、mainに入った変更は数えない（ADR 100、#1739）。
// チェックアウトは、refを指定せず、PRを今のmainにマージしたコミット（refs/pull/N/merge）を、全履歴とともに取る。
test('on a pull request the plan job counts only the files that the pull request changed itself', () => {
  const plan = ciJob('plan');
  assert.match(plan, PLAN_FILES);
  assert.match(plan, /\n {6}- uses: actions\/checkout@v\d+\n {8}with:\n {10}fetch-depth: 0\n {6}- /);
  assert.ok(!plan.includes('github.event.pull_request.base'));
  assert.ok(!/git (diff|ls-files)/.test(plan));
});

// planの段は、パイプのどのコマンドが落ちても落ちる（pipefail）。jobsのnodeが落ちても、jqが`[]`を出して、ジョブを何も言わずに飛ばすことはない。
test('the plan step fails when any command of its pipe fails, and never picks no job in silence', () => {
  assert.match(ciJob('plan'), /\n {8}run: \|\n {10}set -o pipefail\n/);
});

// mainへのプッシュでは、すべてのジョブを回す。betaのジョブだけは回さない（ADR 100の(3)、ADR 092）。
test('a push to main runs every job but the beta ones', () => {
  const ci = read('.github/workflows/ci.yml');
  assert.match(ciJob('plan'), PLAN_FILES);
  const files = execFileSync('git', ['ls-files'], { cwd: ROOT, encoding: 'utf8' }).split('\n').filter(Boolean);
  assert.deepEqual(changedFiles('push', ''), files);
  assert.deepEqual(changedFiles('workflow_dispatch', ''), files);
  assert.deepEqual(jobsFor(files).sort(), PICKABLE().flatMap((n) => [n, ...publishersOf(n)]).filter((n, i, a) => a.indexOf(n) === i).sort());
  assert.ok(ci.includes('cargo metadata') || read('scripts/checks.mjs').includes('cargo metadata'));
});

// guardのジョブは、テストを回す前に、rust-toolchain.tomlのRustを入れる。
// The guard job installs the Rust of rust-toolchain.toml before the tests: jobsFor reads cargo
// metadata, and the tests that run at once would otherwise install it at once, into one folder
test('the guard job installs the rust toolchain before it runs the tests', () => {
  const block = ciJob('guard');
  const install = block.indexOf('- run: rustup toolchain install\n');
  assert.ok(install >= 0, 'no rustup toolchain install in the guard job');
  assert.ok(install < block.indexOf('node scripts/checks.mjs run guard'));
});

// mainのどの回も、新しいプッシュで取り消されず、最後まで回る。PRの回は、同じPRの新しいプッシュで取り消す（ADR 100のConsequences）。
test('every run on main finishes, and a new push to a pull request cancels its run before', () => {
  const ci = read('.github/workflows/ci.yml');
  const block = ci.match(/\nconcurrency:\n((?: {2}[^\n]*\n)+)/)[1];
  assert.match(block, /^ {2}group: ci-\$\{\{ github\.event\.pull_request\.number \|\| \(github\.ref == 'refs\/heads\/main' && github\.run_id\) \|\| github\.ref \}\}$/m);
  assert.match(block, /^ {2}cancel-in-progress: \$\{\{ github\.event_name == 'pull_request' \}\}$/m);
});

// mainへのプッシュで落ちたジョブについて、issueを自動で作る。同じタイトルの開いたissueがあれば作らない。issueを書けるのは、このジョブだけである（ADR 100の(3)）。
test('a failed job on main opens an issue, once, with the right to write issues in that job alone', () => {
  const ci = read('.github/workflows/ci.yml');
  assert.match(ci.split('\njobs:\n')[0], /\npermissions:\n {2}contents: read\n/);
  const block = ciJob('issues');
  assert.match(block, /\n {4}if: always\(\) && github\.event_name == 'push' && github\.ref == 'refs\/heads\/main'\n/);
  assert.match(block, /\n {4}permissions:\n {6}issues: write\n {6}actions: read\n {6}contents: read\n/);
  assert.match(block, /\n {10}RUN_ID: \$\{\{ github\.run_id \}\}\n/);
  assert.match(block, /node scripts\/main-failures\.mjs/);
  assert.equal([...ci.matchAll(/issues: write/g)].length, 1);
  // The ci job does not wait for it: nothing stops on it
  const needs = ci.match(/\n {2}ci:\n {4}if: always\(\)\n {4}needs: \[([^\]]+)\]/)[1];
  assert.ok(!needs.split(',').map((s) => s.trim()).includes('issues'));
});

// 取り消されたジョブ（cancelled）と、走らなかったジョブ（skipped）は、落ちたと数えない。回の全体を取り消しても、本当に落ちたジョブのissueだけを開く。mainの回を手で取り消したとき、落ちていないジョブのissueが4つ開いた（#1634）。
test('a cancelled run of main opens issues only for the jobs that really failed', () => {
  // The run of #1634: the e2e of outliner-react failed, and then the run was cancelled by hand
  const needs = {
    plan: { result: 'success', outputs: { rust: '["journal","client","atlas"]' } },
    guard: { result: 'success' },
    rust: { result: 'success' },
    'outliner-react-e2e': { result: 'failure' },
    'client-native-bridge-apple': { result: 'cancelled' },
    'client-shell-http-apple': { result: 'cancelled' },
    'client-shell-embedded-apple': { result: 'cancelled' },
    'outliner-ios': { result: 'skipped' },
    'outliner-ios-shard': { result: 'skipped' },
    'outliner-ios-coverage': { result: 'cancelled' },
  };
  assert.deepEqual(failedJobs(needs, []), ['outliner-react-e2e']);
  const calls = [];
  const gh = (args) => (calls.push(args), args[1] === 'list' ? '[]' : 'https://github.com/o/r/issues/7\n');
  openIssues(failedJobs(needs, []), { gh, runUrl: 'https://example.test/run/1', sha: 'abc1234' });
  assert.deepEqual(
    calls.filter((args) => args[1] === 'create').map((args) => args[3]),
    [issueTitle('outliner-react-e2e')],
  );
  // A run in which every job was cancelled opens none
  assert.deepEqual(failedJobs({ guard: { result: 'cancelled' }, todo: { result: 'cancelled' }, 'stickies-win': { result: 'skipped' } }, []), []);
});

// matrixのrustが取り消されても、その中で本当に落ちたワークスペースは数える。ランのジョブの結果が、それを教える。落ちたものがなければ、何も数えない。
test('a cancelled matrix counts only its workspaces that really failed', () => {
  const needs = { plan: { result: 'success', outputs: { rust: '["journal","client","atlas"]' } }, rust: { result: 'cancelled' } };
  const run = [
    { name: 'journal', conclusion: 'failure' },
    { name: 'client', conclusion: 'cancelled' },
    { name: 'atlas', conclusion: 'skipped' },
  ];
  assert.deepEqual(failedJobs(needs, run), ['journal']);
  assert.deepEqual(failedJobs(needs, run.slice(1)), []);
  // Without the jobs of the run, nothing tells that a workspace failed
  assert.deepEqual(failedJobs(needs, []), []);
});

// 題は、落ちたscripts/checks.mjsのジョブの名前にする。matrixのrustは、ランのジョブの表示名（ワークスペース）で分ける。シャードは、モジュールで1つにする（#1518）。
test('the issues of main are named by the job of checks.mjs that failed, and an open one is not made again', () => {
  const needs = {
    plan: { result: 'success', outputs: { rust: '["journal","client","atlas"]' } },
    rust: { result: 'failure' },
    'stickies-win': { result: 'failure' },
    todo: { result: 'skipped' },
    guard: { result: 'cancelled' },
    'outliner-ios-shard': { result: 'failure' },
    'outliner-ios': { result: 'failure' },
    'outliner-android-device': { result: 'cancelled' },
  };
  const run = [
    { name: 'journal', conclusion: 'failure' },
    { name: 'client', conclusion: 'success' },
    { name: 'atlas', conclusion: 'cancelled' },
    { name: 'client/apps/native-app/outliner-ios (shard 1)', conclusion: 'failure' },
    { name: 'client/apps/native-app/outliner-ios (shard 3)', conclusion: 'failure' },
    { name: 'ci', conclusion: 'failure' },
  ];
  // A cancelled job did not fail, and neither did a skipped one (#1634): guard, the atlas of the
  // matrix and the shards of outliner-android open no issue
  assert.deepEqual(failedJobs(needs, run), ['journal', 'stickies-win', 'outliner-ios']);
  // Without the jobs of the run, the matrix keeps the id of ci.yml, so that the failure is not lost
  assert.deepEqual(failedJobs(needs, []), ['rust', 'stickies-win', 'outliner-ios']);
  assert.equal(issueTitle('stickies-win'), 'CI on main: the job stickies-win failed');
  const calls = [];
  const gh = (args) => {
    calls.push(args);
    if (args[1] === 'list') return JSON.stringify([{ title: issueTitle('journal') }]);
    if (args[1] === 'create') return 'https://github.com/sosuisen/peta-journal/issues/77\n';
    return '';
  };
  openIssues(['journal', 'stickies-win'], { gh, runUrl: 'https://example.invalid/run/1', sha: 'abc' });
  const created = calls.filter((a) => a[1] === 'create');
  assert.equal(created.length, 1);
  assert.ok(created[0].includes(issueTitle('stickies-win')));
  assert.deepEqual(created[0].slice(created[0].indexOf('--assignee'), created[0].indexOf('--assignee') + 2), ['--assignee', 'sosuisen']);
  // A new issue goes to the Backlog, after it is opened
  assert.deepEqual(calls.at(-1), ['api', '-X', 'PATCH', 'repos/{owner}/{repo}/issues/77', '-f', 'status=Backlog']);
});

// Backlogにできなくても、issueは残り、警告を出して次のissueへ進む（#1518）。
test('an issue of main stays when its status cannot be set to the Backlog', () => {
  const calls = [];
  const warnings = [];
  const gh = (args) => {
    calls.push(args);
    if (args[1] === 'list') return '[]';
    if (args[1] === 'create') return `https://github.com/sosuisen/peta-journal/issues/${calls.length}\n`;
    throw new Error('HTTP 403');
  };
  openIssues(['journal', 'client'], { gh, runUrl: 'u', sha: 'abc', warn: (m) => warnings.push(m) });
  assert.equal(calls.filter((a) => a[1] === 'create').length, 2);
  assert.equal(warnings.length, 2);
  assert.match(warnings[0], /Backlog.*HTTP 403/);
});

// ランのジョブは、GitHubのAPIから読む。読めなければ、警告を出し、ジョブはないものとする。
test('the jobs of the run are read from the API of GitHub, or none when it fails', () => {
  const lines = '{"name":"journal","conclusion":"failure"}\n{"name":"ci","conclusion":null}\n';
  let asked;
  assert.deepEqual(
    runJobs('42', { gh: (args) => ((asked = args), lines) }),
    [{ name: 'journal', conclusion: 'failure' }, { name: 'ci', conclusion: null }],
  );
  assert.deepEqual(asked.slice(0, 3), ['api', '--paginate', 'repos/{owner}/{repo}/actions/runs/42/jobs']);
  const warnings = [];
  assert.deepEqual(runJobs('42', { gh: () => { throw new Error('HTTP 403'); }, warn: (m) => warnings.push(m) }), []);
  assert.equal(warnings.length, 1);
});

// mainへのプッシュで、シャードの中で1回目に落ち、回し直しで通ったテストは、テストごとにissueになる。同じタイトルの開いたissueがあれば作らない。
// 回し直しは、時々落ちるテストを隠さないことを条件に、開発者が認めた（2026-12-03、#1524）。
test('a test that passed only on a rerun on main opens an issue of its own, once', () => {
  const dir = tempFolder('peta-reruns-');
  for (const [folder, text] of [
    ['reruns-outliner-ios-0', 'PetaJournalUITests/JournalScreenTests/testA\n'],
    ['reruns-outliner-ios-1', ''],
    ['reruns-outliner-android-2', 'com.example.ScreenTest#b\n\ncom.example.ScreenTest#c\n'],
  ]) {
    mkdirSync(join(dir, folder));
    writeFileSync(join(dir, folder, 'reruns.txt'), text);
  }
  assert.deepEqual(rerunTests(dir), [
    { module: 'outliner-android', test: 'com.example.ScreenTest#b' },
    { module: 'outliner-android', test: 'com.example.ScreenTest#c' },
    { module: 'outliner-ios', test: 'PetaJournalUITests/JournalScreenTests/testA' },
  ]);
  assert.deepEqual(rerunTests(join(dir, 'none')), []);
  assert.equal(rerunTitle('outliner-ios', 'JournalScreenTests/testA'), 'CI on main: the test JournalScreenTests/testA of outliner-ios passed only on a rerun');
  const calls = [];
  const gh = (args) => {
    calls.push(args);
    if (args[1] === 'list') return JSON.stringify([{ title: rerunTitle('outliner-android', 'com.example.ScreenTest#b') }]);
    if (args[1] === 'create') return 'https://github.com/sosuisen/peta-journal/issues/9\n';
    return '';
  };
  openRerunIssues(rerunTests(dir), { gh, runUrl: 'https://example.invalid/run/1', sha: 'abc' });
  const created = calls.filter((a) => a[1] === 'create');
  assert.deepEqual(
    created.map((a) => a[a.indexOf('--title') + 1]),
    [rerunTitle('outliner-android', 'com.example.ScreenTest#c'), rerunTitle('outliner-ios', 'PetaJournalUITests/JournalScreenTests/testA')],
  );
  for (const args of created) assert.deepEqual(args.slice(args.indexOf('--assignee'), args.indexOf('--assignee') + 2), ['--assignee', 'sosuisen']);
  assert.equal(calls.filter((a) => a.includes('status=Backlog')).length, 2);
});

// シャードのアーティファクトは、回し直したシャードが上書きする。同じ名前のものが2つ残ると、
// まとめのジョブ（pattern）が古い回のものを取り、回し直したシャードが通っても落ちる（#1583）。
test('a shard that runs again replaces its artifacts, so that the jobs after it take the new ones', () => {
  const ci = readFileSync(join(ROOT, '.github/workflows/ci.yml'), 'utf8');
  const uploads = [...ci.matchAll(/uses: actions\/upload-artifact@v\d+\n {8}with:\n((?: {10}.*\n)+)/g)].map((m) => m[1]);
  const ofShards = uploads.filter((u) => /name: .*\$\{\{ matrix\.shard \}\}/.test(u));
  assert.equal(ofShards.length, 5);
  for (const upload of ofShards) assert.match(upload, /\n {10}overwrite: true\n/, upload.split('\n')[0]);
});

// シャードのジョブは、回し直して通ったテストの名前を、小さなアーティファクト（reruns-<モジュール>-<シャード>）で渡す。issuesのジョブは、それを読む。
test('the shards hand the tests that passed on a rerun to the issues job of main', () => {
  for (const [job, path] of [
    ['outliner-ios-shard', 'client/apps/native-app/outliner-ios/build/shards/shard-${{ matrix.shard }}/reruns.txt'],
    ['outliner-android-device', 'client/apps/native-app/outliner-android/app/build/device-tests/shard-${{ matrix.shard }}/reruns.txt'],
  ]) {
    const module = job.replace(/-(shard|device)$/, '');
    assert.ok(
      ciJob(job).includes(`      - if: always()\n        uses: actions/upload-artifact@v7\n        with:\n          name: reruns-${module}-\${{ matrix.shard }}\n          path: ${path}\n`),
      job,
    );
  }
  const block = ciJob('issues');
  const download = block.indexOf('      - uses: actions/download-artifact@v8\n        with:\n          pattern: reruns-*\n          path: ${{ runner.temp }}/reruns\n');
  assert.ok(download > 0);
  assert.ok(download < block.indexOf('node scripts/main-failures.mjs'));
  assert.match(block, /\n {10}RERUNS: \$\{\{ runner\.temp \}\}\/reruns\n/);
  assert.match(read('client/apps/native-app/outliner-ios/shards.mjs'), /writeFileSync\(join\(dir, 'reruns\.txt'\)/);
  assert.match(read('client/apps/native-app/outliner-android/coverage.mjs'), /writeFileSync\(join\(dir, 'reruns\.txt'\)/);
});

// モジュールは、ほかのモジュールの内部の実装に依存しない。例外は、既知の一覧にあるものだけである（ADR 100、#1482）。
test('no module depends on the internal implementation of another module, but for the known ones', () => {
  assert.deepEqual(internalDependencies(ROOT), Object.keys(KNOWN_INTERNAL_DEPENDENCIES));
  for (const issue of Object.values(KNOWN_INTERNAL_DEPENDENCIES)) assert.match(issue, /^#14(86|87|88)$/);
});

// 内部の依存の検査は、ほかのモジュールのソース、書き込み、ビルド、出力への参照を見つけ、パッケージ、道具、テストへの参照は問わない。
// What the check finds and leaves, on a repository of its own
test('the check of internal dependencies finds sources, writes, builds and outputs of another module, and leaves packages, tools and tests', () => {
  const dir = tempFolder('peta-internal-');
  const files = {
    'lib/Cargo.toml': '[package]\nname = "lib"\n',
    'lib/src/lib.rs': '',
    'client/tools/icon/Cargo.toml': '[package]\nname = "icon"\n',
    'shared/Package.swift': '',
    'app/Package.swift': '.package(path: "../shared"),\n.package(path: "../shared/generated/Types"),\n',
    'app/generate.sh':
      'here=$(cd "$(dirname "$0")" && pwd)\nrust="$here/.."\n(cd "$rust" && cargo run -p lib --bin codegen)\nout="$here/../shared/out"\ncargo run -p icon\n',
    'app/coverage.sh': 'cd ../lib/src\n',
    'app/tests/a.swift': 'let p = "../../lib/src/lib.rs"\n',
    'web/package.json': JSON.stringify({ scripts: { build: 'tsc', test: 'node ../lib/src' }, devDependencies: { x: 'file:../lib' } }),
    'web/tsconfig.json': '{\n  // a comment\n  "include": ["src", "../rust-toolchain.toml",],\n}\n',
    'el/main.el': '(expand-file-name "../target/release/lib" here)\n',
  };
  for (const [path, text] of Object.entries(files)) {
    mkdirSync(join(dir, dirname(path)), { recursive: true });
    writeFileSync(join(dir, path), text);
  }
  execFileSync('git', ['init', '-q'], { cwd: dir });
  execFileSync('git', ['add', '.'], { cwd: dir });
  assert.deepEqual(internalDependencies(dir), [
    'app/Package.swift: ../shared/generated/Types (inside shared)',
    'app/generate.sh: @HERE@/../shared/out (inside shared)',
    'app/generate.sh: -p lib (builds lib from its sources)',
    'el/main.el: ../target/release/lib (the output of a build)',
  ]);
});

const gitRepo = (prefix, files) => {
  const dir = tempFolder(prefix);
  for (const [path, text] of Object.entries(files)) {
    mkdirSync(join(dir, dirname(path)), { recursive: true });
    writeFileSync(join(dir, path), text);
  }
  execFileSync('git', ['init', '-q'], { cwd: dir });
  execFileSync('git', ['add', '.'], { cwd: dir });
  return dir;
};

// 内部の依存の検査は、ほかのモジュールのdist/への参照は問わず、その外への参照を見つける（ADR 101）。
// What another module publishes is its dist/ (ADR 101): a module may read it, and nothing else in
// the folder of the other module
test('the check of internal dependencies leaves the dist/ of another module, and finds what is outside it', () => {
  const dir = gitRepo('peta-internal-dist-', {
    'bridge/Cargo.toml': '[package]\nname = "bridge"\n',
    'bridge/generated/Types.cs': '',
    'app/Package.swift': '.package(path: "../bridge/dist/swift/Types"),\n.package(path: "../bridge/generated/Types"),\n',
    'app/generate.sh':
      'here=$(cd "$(dirname "$0")" && pwd)\ncp -r "$here/../bridge/dist/lib" out\ncp "$here/../bridge/distant/x" out\ncp "$here/../bridge/target/dist/x" out\ncp "$here/../bridge/src/dist/x" out\n',
  });
  assert.deepEqual(internalDependencies(dir), [
    'app/Package.swift: ../bridge/generated/Types (inside bridge)',
    'app/generate.sh: @HERE@/../bridge/distant/x (inside bridge)',
    'app/generate.sh: @HERE@/../bridge/target/dist/x (the output of a build)',
    'app/generate.sh: @HERE@/../bridge/src/dist/x (inside bridge)',
  ]);
});

// 内部の依存の検査は、どの引用符の中の道も、join()やresolve()でつないだ道も見つける（#1504）。
// A path in a source may be in any quotes, or in pieces joined by `join()` or `resolve()` from the
// folder of the file, as a vite `resolve.alias` is (#1504)
test('the check of internal dependencies finds paths in any quotes and in the pieces of join and resolve', () => {
  const dir = gitRepo('peta-internal-join-', {
    'lib/Cargo.toml': '[package]\nname = "lib"\n',
    'app/package.json': '{}',
    'app/vite.config.ts':
      "export default { resolve: { alias: { '@lib': resolve(__dirname, '../lib/src'), '@pub': resolve(__dirname, '../lib/dist') } } };\n",
    'app/border.mjs':
      "const a = join(HERE, '..', 'lib', 'web');\nconst b = `../lib/js`;\nconst c = `../${x}/js`;\nconst d = join(HERE, 'src', 'atlas');\nconst e = join(HERE, '..', 'lib', 'dist');\n",
  });
  assert.deepEqual(internalDependencies(dir), [
    'app/border.mjs: ../lib/js (inside lib)',
    'app/border.mjs: ../lib/web (inside lib)',
    'app/vite.config.ts: ../lib/src (inside lib)',
  ]);
});

// 内部の依存の検査は、ほかのモジュールのジョブの公開の段を回すビルドを見つける（ADR 101、#1494）。
// The publish steps of a module are stages of its job in scripts/checks.mjs (ADR 101): the build
// of another module must not run them
test('the check of internal dependencies finds a build that runs the job of another module', () => {
  const dir = gitRepo('peta-internal-publish-', {
    'scripts/checks.mjs':
      "export const JOBS = {\n  guard: {\n    dir: '.',\n    steps: [{ run: 'x' }],\n  },\n  bridge: {\n    dir: 'libs/bridge',\n    steps: [\n      { run: 'cargo test' },\n      { publish: true, run: 'cargo build' },\n    ],\n  },\n  lint: {\n    dir: 'libs/lint',\n    steps: [{ run: 'cargo clippy' }],\n  },\n  'my-app': {\n    dir: 'app',\n    steps: [{ publish: true, run: 'y' }],\n  },\n};\n",
    'libs/bridge/Cargo.toml': '[package]\nname = "bridge"\n',
    'app/package.json': JSON.stringify({
      scripts: { build: 'node ../scripts/checks.mjs run bridge && vite build', self: 'node ../scripts/checks.mjs run my-app' },
    }),
    'app/build.gradle.kts': 'tasks.register<Exec>("bridge") { commandLine("node", "../scripts/checks.mjs", "run", "bridge") }\n',
    'app/generate.ps1': 'node (Join-Path $PSScriptRoot ../scripts/checks.mjs) run bridge\n',
    // Jobs without a publish stage: running them publishes nothing (#1494)
    'app/debug.sh': 'node scripts/checks.mjs run guard\nnode scripts/checks.mjs run lint\n',
  });
  assert.deepEqual(internalDependencies(dir), [
    'app/build.gradle.kts: checks.mjs run bridge (runs the publish stage of the job bridge of libs/bridge)',
    'app/generate.ps1: checks.mjs run bridge (runs the publish stage of the job bridge of libs/bridge)',
    'app/package.json: checks.mjs run bridge (runs the publish stage of the job bridge of libs/bridge)',
  ]);
});

// ジョブは、usesのモジュールの公開の段を、先に1回だけ回す。CIでは回さない（ADR 101、#1494）。
// A publish stage (`publish: true`) writes into the dist/ of its module (ADR 101). The job of a
// shell names in `uses` the files of the module whose dist/ it needs. Run anywhere but in the CI,
// the job runs first the publish stages of those modules, and only those steps of them, each
// once in the run of many jobs. In the CI, the dist/ comes from the job that publishes it (#1494)
test('a job runs first the publish stages of the modules it uses, once, and not in the ci', async () => {
  const dir = tempFolder('peta-publish-');
  const out = join(dir, 'out.txt');
  const write = (word) => `node -e "require('fs').appendFileSync(process.argv[1], '${word} ')" "${out}"`;
  JOBS['test-bridge'] = { dir: 'scripts', modules: [], steps: [{ run: write('test') }, { publish: true, run: write('publish') }] };
  JOBS['test-shell'] = { dir: '.', modules: [], uses: ['scripts/checks.mjs'], steps: [{ run: write('shell') }] };
  JOBS['test-left'] = { dir: '.', modules: [], uses: ['scripts/checks.mjs'], steps: [{ ciOnly: true, run: write('left') }] };
  const written = () => (existsSync(out) ? readFileSync(out, 'utf8') : '');
  try {
    assert.deepEqual(publishersOf('test-shell'), ['test-bridge']);
    assert.deepEqual(publishersOf('test-bridge'), []);
    const published = new Set();
    const quiet = { log: () => {}, published };
    assert.equal((await runJob('test-shell', quiet)).failed, undefined);
    assert.equal((await runJob('test-shell', quiet)).failed, undefined);
    assert.equal(written(), 'publish shell shell ');
    // The hook skips every step of the job: nothing is published for it
    writeFileSync(out, '');
    assert.equal((await runJob('test-left', { log: () => {}, published: new Set(), screen: false })).failed, undefined);
    assert.equal(written(), '');
    // The CI
    assert.equal((await runJob('test-shell', { log: () => {}, published: new Set(), strict: true })).failed, undefined);
    assert.equal(written(), 'shell ');
    // A publish stage that fails fails the job
    JOBS['test-bridge'].steps[1].run = 'node -e "process.exit(3)"';
    const failed = await runJob('test-shell', { log: () => {}, published: new Set() });
    assert.equal(failed.failed?.step, 'test-bridge: node -e "process.exit(3)"');
  } finally {
    delete JOBS['test-bridge'];
    delete JOBS['test-shell'];
    delete JOBS['test-left'];
  }
});

// publishは、名前を挙げたジョブが使うモジュールの公開の段だけを、それぞれ1回だけ回す。ジョブ自身の段は回さない。知らないジョブの名前では止まる。release-allは、これでアプリのビルドの前にdist/を作る
test('publish runs the publish stages of what the jobs use, once each, and no step of the jobs', async () => {
  const dir = tempFolder('peta-publish-for-');
  const out = join(dir, 'out.txt');
  const write = (word) => `node -e "require('fs').appendFileSync(process.argv[1], '${word} ')" "${out}"`;
  JOBS['test-bridge'] = { dir: 'scripts', modules: [], steps: [{ run: write('test') }, { publish: true, run: write('bridge') }] };
  JOBS['test-other'] = { dir: '.github', modules: [], steps: [{ publish: true, run: write('other') }] };
  JOBS['test-shell'] = { dir: '.', modules: [], uses: ['scripts/checks.mjs'], steps: [{ run: write('shell') }] };
  JOBS['test-both'] = { dir: '.', modules: [], uses: ['scripts/checks.mjs', '.github/workflows/ci.yml'], steps: [{ run: write('both') }] };
  const written = () => (existsSync(out) ? readFileSync(out, 'utf8') : '');
  try {
    const published = new Set();
    const result = await publishFor(['test-shell', 'test-both'], { log: () => {}, published });
    assert.deepEqual(result, { failed: undefined, skipped: [] });
    assert.equal(written(), 'bridge other ');
    // A job that publishes before its first step says which publish stages ran
    const fresh = await runJob('test-shell', { log: () => {}, published: new Set() });
    assert.deepEqual(
      fresh.ran.filter((s) => s.publish).map((s) => s.step),
      [`test-bridge: ${write('bridge')}`],
    );
    assert.equal(written(), 'bridge other bridge shell ');
    // A job run after it does not publish again
    assert.equal((await runJob('test-shell', { log: () => {}, published })).failed, undefined);
    assert.equal(written(), 'bridge other bridge shell shell ');
    await assert.rejects(publishFor(['test-shell', 'no-such-job'], { log: () => {}, published: new Set() }));
  } finally {
    delete JOBS['test-bridge'];
    delete JOBS['test-other'];
    delete JOBS['test-shell'];
    delete JOBS['test-both'];
  }
});

// release-allがpublishに渡すジョブの名前は、すべてchecks.mjsのジョブである。名前が変わると、ここで落ちる
test('the jobs that release-all publishes for are jobs of checks.mjs', () => {
  const ps1 = read('release-all.ps1').match(/checks\.mjs" publish ([\w -]+)/)[1].trim().split(/\s+/);
  const sh = [...read('release-all.sh').matchAll(/^\s*(?:\[.*\] && )?publish_for="(?:\$publish_for )?([\w -]+)"$/gm)].flatMap((m) => m[1].trim().split(/\s+/));
  assert.ok(ps1.includes('outliner-react') && ps1.includes('stickies-win'), ps1.join(' '));
  assert.ok(sh.includes('outliner-react') && sh.includes('stickies-mac'), sh.join(' '));
  for (const name of [...ps1, ...sh]) assert.ok(JOBS[name], `${name} is not a job`);
});

// 変更が選ぶジョブは、それが使うものを公開するジョブを連れてくる（#1494）。
// The hook and the CI pick the job that publishes what a picked job uses (#1494)
test('the jobs that a change picks bring the jobs that publish what they use', () => {
  assert.deepEqual(publishersOf('outliner-react'), ['atlas-web', 'client-web-bridge']);
  assert.deepEqual(publishersOf('outliner-react-e2e'), ['atlas-web', 'client-web-bridge']);
  assert.ok(jobsFor(['client/apps/web-app/outliner-react/src/App.tsx']).includes('atlas-web'));
  assert.ok(!jobsFor(['client/apps/web-app/todo/src/main.tsx']).includes('atlas-web'));
  assert.ok(jobsFor(['client/apps/web-app/outliner-react/src/App.tsx']).includes('client-web-bridge'));
  assert.ok(!jobsFor(['client/apps/web-app/todo/src/main.tsx']).includes('client-web-bridge'));
  assert.deepEqual(publishersOf('outliner-android'), ['client-native-bridge-android', 'client-shell-embedded-android']);
  for (const publisher of publishersOf('outliner-android')) {
    assert.ok(jobsFor(['client/apps/native-app/outliner-android/app/src/main/AndroidManifest.xml']).includes(publisher), publisher);
  }
  // Each Apple shell brings the Swift border of client-native-bridge and its own core, and no
  // Android bridge: a publish job names the folder of the dist/ it makes (`publishes`)
  assert.deepEqual(publishersOf('stickies-mac'), ['client-native-bridge-apple', 'client-shell-http-apple']);
  assert.deepEqual(publishersOf('outliner-ios'), ['client-native-bridge-apple', 'client-shell-embedded-apple']);
  for (const publisher of publishersOf('stickies-mac')) {
    assert.ok(jobsFor(['client/apps/native-app/stickies-mac/Sources/PetaBorder/Shell.swift']).includes(publisher), publisher);
  }
  // stickies-win brings the C# border of client-native-bridge and the core of client-shell-http
  assert.deepEqual(publishersOf('stickies-win'), ['client-native-bridge-csharp', 'client-shell-http-csharp']);
  for (const publisher of publishersOf('stickies-win')) {
    assert.ok(jobsFor(['client/apps/native-app/stickies-win/PetaBorder/Shell.cs']).includes(publisher), publisher);
  }
  // outliner-ios is no longer beta (#1481): a change of the core brings it with its publishers
  for (const publisher of publishersOf('outliner-ios')) {
    assert.ok(jobsFor(['client/libs/client-core/src/app.rs']).includes(publisher), publisher);
  }
  for (const name of Object.keys(JOBS)) {
    if (!['outliner-react', 'outliner-react-e2e', 'outliner-android', 'stickies-win', 'stickies-mac', 'outliner-ios', 'emacs-e2e'].includes(name)) {
      assert.deepEqual(publishersOf(name), [], name);
    }
  }
});

// client-web-bridgeは、wasmと境界の型をdist/に公開する。outliner-reactはそこからだけ読み、なければ作り方を添えて止まる（ADR 101、#1494）。
// client-web-bridge publishes the wasm and the TypeScript types of the border in its dist/, and
// does nothing else. outliner-react reads them only from there, and stops with how to make them
// when they are not there (ADR 101, #1494)
test('the web bridge publishes in its dist, and outliner-react reads only that', async () => {
  const bridge = JOBS['client-web-bridge'];
  assert.equal(bridge.dir, 'client/libs/client-web-bridge');
  assert.deepEqual(bridge.modules, []);
  assert.deepEqual(
    bridge.steps.map((s) => [s.publish, s.cwd, s.run]),
    [
      [true, undefined, 'wasm-pack build . --target web --release --out-dir dist/wasm --out-name bridge --no-pack'],
      [true, undefined, 'cargo run -q -p client-web-bridge --bin web-codegen -- dist/border'],
    ],
  );
  const steps = Object.entries(JOBS).flatMap(([job, { steps }]) => steps.filter((s) => s.publish).map((s) => `${job}: ${s.run}`));
  assert.deepEqual(
    steps.filter((s) => s.startsWith('client-web-bridge:')),
    bridge.steps.map((s) => `client-web-bridge: ${s.run}`),
  );

  const { scripts } = JSON.parse(read('client/apps/web-app/outliner-react/package.json'));
  assert.equal(scripts.border, 'node border.mjs');
  assert.equal(scripts.prebuild, 'npm run border');
  assert.equal(scripts.predev, 'npm run border');
  assert.equal(scripts.wasm, undefined);
  assert.equal(scripts.types, undefined);
  for (const script of Object.values(scripts)) assert.doesNotMatch(script, /wasm-pack|cargo|client-web-bridge/);
  assert.match(read('.gitignore'), /^dist\/$/m);

  const { copyBorder } = await import('../client/apps/web-app/outliner-react/border.mjs');
  const dir = tempFolder('peta-border-');
  const dist = join(dir, 'dist');
  const src = join(dir, 'src');
  assert.throws(
    () => copyBorder(dist, src),
    (e) => e.message.includes(dist) && e.message.includes('node scripts/checks.mjs run client-web-bridge'),
  );
  mkdirSync(join(dist, 'wasm'), { recursive: true });
  mkdirSync(join(dist, 'border', 'serde'), { recursive: true });
  writeFileSync(join(dist, 'wasm', 'bridge.js'), 'wasm');
  writeFileSync(join(dist, 'border', 'serde', 'json.ts'), 'json');
  mkdirSync(join(src, 'wasm'), { recursive: true });
  writeFileSync(join(src, 'wasm', 'old.js'), 'old');
  copyBorder(dist, src);
  assert.equal(readFileSync(join(src, 'wasm', 'bridge.js'), 'utf8'), 'wasm');
  assert.equal(readFileSync(join(src, 'border', 'serde', 'json.ts'), 'utf8'), 'json');
  assert.equal(existsSync(join(src, 'wasm', 'old.js')), false);
});

// CIでは、client-web-bridgeのジョブが、dist/を同じ回のアーティファクトでoutliner-reactのジョブに渡す（ADR 101、#1494）。
// In the CI, the job of the bridge hands its dist/ to the jobs of the shell, as an artifact of the
// same run, never from a cache (ADR 101, #1494)
test('the ci hands the dist of the web bridge to the jobs of outliner-react as an artifact', () => {
  const bridge = ciJob('client-web-bridge');
  assert.match(bridge, /\n {6}- uses: taiki-e\/install-action@v2\n {8}with:\n {10}tool: wasm-pack@[\d.]+\n/);
  assert.match(
    bridge,
    /\n {6}- uses: actions\/upload-artifact@v7\n {8}with:\n {10}name: client-web-bridge-dist\n {10}path: client\/libs\/client-web-bridge\/dist\n {10}if-no-files-found: error\n/,
  );
  for (const name of ['outliner-react', 'outliner-react-e2e']) {
    const block = ciJob(name);
    const download = block.indexOf(
      '      - uses: actions/download-artifact@v8\n        with:\n          name: client-web-bridge-dist\n          path: client/libs/client-web-bridge/dist\n',
    );
    assert.ok(download > 0, name);
    assert.ok(download < block.indexOf(`node scripts/checks.mjs run ${name}`), name);
    assert.doesNotMatch(block, /wasm-pack|actions\/cache/, name);
  }
  assert.doesNotMatch(bridge, /actions\/cache/);
  assert.match(ciJob('ci'), /needs: \[[^\]]*\bclient-web-bridge\b/);
});

// atlas/web publishes the declarations of its canvas (atlas-api.d.ts, written by hand and kept
// with atlas.ts by tsc) in its dist/, and does nothing else. outliner-react reads them only from
// there, and stops with how to make them when they are not there (ADR 101, #1487)
const ATLAS_FILES = ['atlas-api.d.ts', 'atlas.js', 'pixi.min.js'];

// atlas/webは、キャンバスの宣言とスクリプトをdist/に公開する。outliner-reactはそこからだけ読み、なければ作り方を添えて止まる（ADR 101、#1487）。
test('atlas publishes the declarations and the scripts of its canvas in its dist, and outliner-react reads only that', async () => {
  const atlas = JOBS['atlas-web'];
  assert.equal(atlas.dir, 'atlas/web');
  assert.deepEqual(atlas.modules, []);
  assert.deepEqual(
    atlas.steps.map((s) => [s.publish, s.os, s.ciOnly, s.cwd, s.run]),
    [
      [true, undefined, undefined, undefined, `node -e "require('fs').rmSync('dist', { recursive: true, force: true })"`],
      [true, undefined, undefined, undefined, `node -e "require('fs').cpSync('atlas-api.d.ts', 'dist/atlas-api.d.ts')"`],
      [true, undefined, undefined, undefined, `node -e "require('fs').cpSync('atlas.js', 'dist/atlas.js')"`],
      [true, undefined, undefined, undefined, `node -e "require('fs').cpSync('pixi.min.js', 'dist/pixi.min.js')"`],
    ],
  );
  // The jobs use the committed file: a change of it is a change of the API (ADR 100)
  for (const name of ['outliner-react', 'outliner-react-e2e']) {
    for (const file of ATLAS_FILES) assert.ok(JOBS[name].uses.includes(`atlas/web/${file}`), `${name} ${file}`);
  }

  const app = 'client/apps/web-app/outliner-react';
  assert.deepEqual(JSON.parse(read(`${app}/tsconfig.app.json`)).include, ['src']);
  for (const file of ['.gitignore', '.prettierignore']) assert.match(read(`${app}/${file}`), /^src\/atlas$/m, file);
  assert.match(read(`${app}/eslint.config.mjs`), /'src\/atlas'/);

  // Vite reads the scripts only from the copies in src/atlas (#1504)
  const vite = read(`${app}/vite.config.ts`);
  assert.match(vite, /'@atlas-web': join\(here, 'src', 'atlas'\)/);
  assert.doesNotMatch(vite, /'atlas', 'web'/);
  assert.match(read(`${app}/src/atlasScripts.ts`), /from '@atlas-web\/pixi\.min\.js\?url'/);

  const { copyAtlas } = await import(`../${app}/border.mjs`);
  const dir = tempFolder('peta-atlas-api-');
  const dist = join(dir, 'dist');
  const src = join(dir, 'src');
  mkdirSync(dist, { recursive: true });
  for (const missing of ATLAS_FILES) {
    for (const file of ATLAS_FILES) writeFileSync(join(dist, file), file);
    rmSync(join(dist, missing));
    assert.throws(
      () => copyAtlas(dist, src),
      (e) => e.message.includes(join(dist, missing)) && e.message.includes('node scripts/checks.mjs run atlas-web'),
      missing,
    );
  }
  for (const file of ATLAS_FILES) writeFileSync(join(dist, file), file);
  mkdirSync(join(src, 'atlas'), { recursive: true });
  writeFileSync(join(src, 'atlas', 'old.d.ts'), 'old');
  copyAtlas(dist, src);
  for (const file of ATLAS_FILES) assert.equal(readFileSync(join(src, 'atlas', file), 'utf8'), file);
  assert.equal(existsSync(join(src, 'atlas', 'old.d.ts')), false);
});

// CIでは、atlas-webのジョブが、dist/を同じ回のアーティファクトでoutliner-reactのジョブに渡す（ADR 101、#1487）。
// In the CI, the job of atlas/web hands its dist/ to the jobs of outliner-react, as an artifact of
// the same run (ADR 101, #1487)
test('the ci hands the dist of atlas/web to the jobs of outliner-react as an artifact', () => {
  const atlas = ciJob('atlas-web');
  assert.match(
    atlas,
    /\n {6}- uses: actions\/upload-artifact@v7\n {8}with:\n {10}name: atlas-web-dist\n {10}path: atlas\/web\/dist\n {10}if-no-files-found: error\n/,
  );
  assert.doesNotMatch(atlas, /actions\/cache/);
  for (const name of ['outliner-react', 'outliner-react-e2e']) {
    const block = ciJob(name);
    const download = block.indexOf('      - uses: actions/download-artifact@v8\n        with:\n          name: atlas-web-dist\n          path: atlas/web/dist\n');
    assert.ok(download > 0, name);
    assert.ok(download < block.indexOf(`node scripts/checks.mjs run ${name}`), name);
  }
});

// outliner-emacsは、プログラムをdist/に公開する。Emacsのアプリとe2eのテストは、そこからだけ読み、target/からは読まない（ADR 101、#1488）。
// outliner-emacs publishes its program in its dist/ with cargo install, from its own folder. The
// Lisp app and the E2E tests read it only there, never from target/ (ADR 101, #1488)
test('outliner-emacs publishes its program in its dist, and the emacs app and its e2e tests read only that', () => {
  const shell = JOBS['outliner-emacs'];
  assert.equal(shell.dir, 'client/apps/emacs/outliner');
  assert.deepEqual(shell.modules, []);
  assert.deepEqual(
    shell.steps.map((s) => [s.publish, s.os, s.ciOnly, s.cwd, s.run]),
    [
      [true, undefined, undefined, undefined, `node -e "require('fs').rmSync('dist', { recursive: true, force: true })"`],
      [true, undefined, undefined, undefined, 'cargo install --locked --path . --root dist'],
    ],
  );
  const e2e = JOBS['emacs-e2e'];
  // The shell, and the REST API of the server that the tests talk to
  assert.deepEqual(e2e.uses, ['client/apps/emacs/outliner/', 'journal/journal-server/', 'journal/journal-api-types/']);
  assert.deepEqual(publishersOf('emacs-e2e'), ['outliner-emacs']);
  assert.ok(jobsFor(['client/apps/emacs/outliner/lisp/peta-journal.el']).includes('outliner-emacs'));
  assert.ok(!e2e.steps.some((s) => /outliner-emacs/.test(s.run)), 'no build of the shell in emacs-e2e');
  const EXE = process.platform === 'win32' ? '.exe' : '';
  for (const step of e2e.steps.filter((s) => s.programs)) {
    assert.ok(step.programs.includes(`client/apps/emacs/outliner/dist/bin/outliner-emacs${EXE}`));
    assert.ok(!step.programs.some((p) => p.startsWith('client/target/')));
  }
  const dir = 'client/apps/emacs/outliner';
  for (const file of ['lisp/peta-journal.el', 'lisp/test/peta-journal-e2e.el', 'release.sh', 'release.ps1']) {
    assert.doesNotMatch(read(`${dir}/${file}`), /target/, file);
  }
  assert.match(read(`${dir}/lisp/test/peta-journal-e2e.el`), /"\.\.\/\.\.\/dist\/bin\/"/);
  for (const file of ['release.sh', 'release.ps1']) assert.match(read(`${dir}/${file}`), /checks\.mjs['"]? run outliner-emacs/, file);
});

// CIでは、outliner-emacsのジョブが、dist/を同じ回のアーティファクトでemacs-e2eのジョブに渡す。受け取ったジョブは、プログラムを実行できるようにし直す。
// In the CI, the job of outliner-emacs hands its dist/ to the emacs-e2e job, as an artifact of the
// same run. An artifact loses the mode of a file, so the job makes the program executable again
test('the ci hands the dist of outliner-emacs to the emacs-e2e job as an artifact', () => {
  const shell = ciJob('outliner-emacs');
  assert.match(
    shell,
    /\n {6}- uses: actions\/upload-artifact@v7\n {8}with:\n {10}name: outliner-emacs-dist\n {10}path: client\/apps\/emacs\/outliner\/dist\n {10}if-no-files-found: error\n/,
  );
  assert.doesNotMatch(shell, /actions\/cache/);
  const block = ciJob('emacs-e2e');
  const download = block.indexOf('      - uses: actions/download-artifact@v8\n        with:\n          name: outliner-emacs-dist\n          path: client/apps/emacs/outliner/dist\n');
  const chmod = block.indexOf('      - run: chmod +x client/apps/emacs/outliner/dist/bin/outliner-emacs\n');
  const run = block.indexOf('node scripts/checks.mjs run emacs-e2e');
  assert.ok(download > 0 && download < chmod && chmod < run);
});

// CIだけが回す公開の段は、フックが飛ばし、その名を挙げる。手で回すときは回る（#1495）。
// A publish stage is skipped as the steps of a job are: the hook skips one for the CI only, and
// names it. Run by hand, it runs (#1495)
test('the hook skips a publish stage for the ci only, and names it', async () => {
  const dir = tempFolder('peta-publish-skip-');
  const out = join(dir, 'out.txt');
  const write = (word) => `node -e "require('fs').appendFileSync(process.argv[1], '${word} ')" "${out}"`;
  JOBS['test-bridge'] = { dir: 'scripts', modules: [], steps: [{ does: 'prepare', publish: true, ciOnly: true, run: write('publish') }] };
  JOBS['test-shell'] = { dir: '.', modules: [], uses: ['scripts/checks.mjs'], steps: [{ run: write('shell') }] };
  const written = () => (existsSync(out) ? readFileSync(out, 'utf8') : '');
  try {
    const hook = await runJob('test-shell', { log: () => {}, published: new Set(), screen: false });
    assert.equal(hook.failed, undefined);
    assert.equal(written(), 'shell ');
    assert.deepEqual(hook.skipped, [{ step: `test-bridge: ${write('publish')}`, why: 'CIが回すので、フックは回さない', does: 'prepare', publish: true }]);
    writeFileSync(out, '');
    assert.equal((await runJob('test-shell', { log: () => {}, published: new Set() })).failed, undefined);
    assert.equal(written(), 'publish shell ');
  } finally {
    delete JOBS['test-bridge'];
    delete JOBS['test-shell'];
  }
});

// Androidのブリッジ（client-native-bridge-androidとclient-shell-embedded-android）は、dist/に公開する。outliner-androidはそこからだけ読み、なければ作り方を添えて止まる（ADR 101、#1495）。
// client-native-bridge-android publishes the Kotlin of the border and the core as a library for
// each kind of Android device in its dist/, on Linux. outliner-android reads them only from there,
// and stops with how to make them when they are not there (ADR 101, #1495)
test('the android bridge publishes in its dist, and outliner-android reads only that', async () => {
  const bridge = JOBS['client-native-bridge-android'];
  assert.equal(bridge.dir, 'client/libs/client-native-bridge');
  assert.deepEqual(bridge.modules, []);
  assert.deepEqual(
    bridge.steps.map((s) => [s.publish, s.os, s.ciOnly, s.cwd, s.needs, s.run]),
    [
      [true, 'linux', true, undefined, undefined, 'rm -rf dist/android'],
      [true, 'linux', true, undefined, undefined, 'cargo run -q -p client-native-bridge --features facet_typegen --bin codegen -- kotlin dist/android'],
    ],
  );
  // The core and the class that calls it are published by client-shell-embedded, in its own dist/
  const embedded = JOBS['client-shell-embedded-android'];
  assert.equal(embedded.dir, 'client/libs/client-shell-embedded');
  assert.deepEqual(embedded.modules, []);
  assert.deepEqual(
    embedded.steps.map((s) => [s.publish, s.os, s.ciOnly, s.cwd, s.needs, s.run]),
    [
      [true, 'linux', true, undefined, undefined, 'rm -rf dist/android'],
      [true, 'linux', true, undefined, ['ANDROID_NDK_HOME'], './pack-android.sh'],
    ],
  );
  assert.match(read('client/libs/client-shell-embedded/boltffi.toml'), /\[targets\.android\]\nenabled = true\n(?:#.*\n)*output = "dist\/android"\n/);
  assert.match(read('client/libs/client-shell-embedded/pack-android.sh'), /boltffi pack android --release/);

  const app = 'client/apps/native-app/outliner-android';
  assert.equal(JOBS['outliner-android'].steps[0].needs, undefined);
  for (const file of ['generate.sh', 'generate.ps1']) {
    const text = read(`${app}/${file}`);
    assert.match(text, /border\.mjs/, file);
    assert.doesNotMatch(text, /cargo|boltffi|libs\/client-shell-embedded|libs\/client-native-bridge/, file);
  }
  const { copyBorder } = await import(`../${app}/border.mjs`);
  const dir = tempFolder('peta-android-border-');
  const border = join(dir, 'bridge');
  const core = join(dir, 'embedded');
  const generated = join(dir, 'generated');
  mkdirSync(join(border, 'kotlin', 'com'), { recursive: true });
  // The generator writes a build script for a project of its own; Gradle would compile it here
  writeFileSync(join(border, 'kotlin', 'build.gradle.kts'), 'project');
  writeFileSync(join(border, 'kotlin', 'com', 'Types.kt'), 'types');
  assert.throws(
    () => copyBorder({ border, core }, generated),
    (e) => e.message.includes(join(core, 'kotlin')) && e.message.includes('node scripts/checks.mjs run client-shell-embedded-android'),
  );
  assert.throws(
    () => copyBorder({ border: join(dir, 'none'), core }, generated),
    (e) => e.message.includes('node scripts/checks.mjs run client-native-bridge-android'),
  );
  mkdirSync(join(core, 'kotlin', 'com'), { recursive: true });
  mkdirSync(join(core, 'jniLibs', 'x86_64'), { recursive: true });
  writeFileSync(join(core, 'kotlin', 'com', 'PetaCore.kt'), 'core');
  writeFileSync(join(core, 'jniLibs', 'x86_64', 'libcore.so'), 'so');
  mkdirSync(join(generated, 'kotlin'), { recursive: true });
  writeFileSync(join(generated, 'kotlin', 'Old.kt'), 'old');
  copyBorder({ border, core }, generated);
  assert.equal(readFileSync(join(generated, 'kotlin', 'com', 'Types.kt'), 'utf8'), 'types');
  assert.equal(readFileSync(join(generated, 'kotlin', 'com', 'PetaCore.kt'), 'utf8'), 'core');
  assert.equal(readFileSync(join(generated, 'jniLibs', 'x86_64', 'libcore.so'), 'utf8'), 'so');
  assert.equal(existsSync(join(generated, 'kotlin', 'build.gradle.kts')), false);
  assert.equal(existsSync(join(generated, 'kotlin', 'Old.kt')), false);
});

// CIでは、Androidのブリッジのジョブが、dist/を同じ回のアーティファクトでoutliner-androidの作るジョブに渡す。シャードとカバレッジのジョブは、ブリッジを使わない（ADR 101、#1495）。
// In the CI, the job of the Android bridge builds it for the emulator and hands its dist/ to the
// build job of outliner-android as an artifact of the same run. The shards and the coverage job
// take the app that the build job built, and need no bridge (ADR 101, #1495)
test('the ci hands the dist of the android bridge to the build job of outliner-android as an artifact', () => {
  const embedded = ciJob('client-shell-embedded-android');
  assert.match(embedded, /\n {6}- run: rustup target add x86_64-linux-android\n/);
  assert.match(embedded, /cargo install boltffi_cli --version =0\.32\.1/);
  assert.match(embedded, /\n {6}- run: node scripts\/checks\.mjs run client-shell-embedded-android\n {8}env:\n {10}PETA_ANDROID_ABIS: x86_64\n/);
  assert.match(ciJob('client-native-bridge-android'), /\n {6}- run: node scripts\/checks\.mjs run client-native-bridge-android\n/);
  assert.doesNotMatch(ciJob('client-native-bridge-android'), /boltffi|x86_64-linux-android/);
  const build = ciJob('outliner-android');
  for (const [job, dir] of [
    ['client-native-bridge-android', 'client/libs/client-native-bridge'],
    ['client-shell-embedded-android', 'client/libs/client-shell-embedded'],
  ]) {
    assert.ok(
      ciJob(job).includes(
        `      - uses: actions/upload-artifact@v7\n        with:\n          name: ${job}-dist\n          path: ${dir}/dist\n          if-no-files-found: error\n`,
      ),
      job,
    );
    const download = build.indexOf(`      - uses: actions/download-artifact@v8\n        with:\n          name: ${job}-dist\n          path: ${dir}/dist\n`);
    assert.ok(download > 0, job);
    assert.ok(download < build.indexOf('node scripts/checks.mjs run outliner-android'), job);
    assert.match(ciJob('ci'), new RegExp(`needs: \\[[^\\]]*\\b${job}\\b`), job);
  }
  assert.doesNotMatch(build, /boltffi|rustup|rust-cache/);
  for (const name of ['outliner-android-device', 'outliner-android-coverage']) {
    assert.doesNotMatch(ciJob(name), /client-native-bridge|client-shell-embedded|boltffi|cargo/, name);
  }
});

// 公開の段は、自分のジョブのフォルダーで回る（ADR 101、#1495）。
// A publish stage writes only into the dist/ of its own module: it runs in the folder of its job
// (ADR 101, #1495)
test('a publish stage runs in the folder of its own job', () => {
  for (const [job, { steps }] of Object.entries(JOBS)) {
    for (const step of steps.filter((s) => s.publish)) assert.equal(step.cwd, undefined, `${job}: ${step.run}`);
  }
});

// 内部の依存の検査は、ほかのモジュールへ書くboltffi.tomlを見つける。そのモジュールのdist/へ書くものも見つける（ADR 101、#1495）。
// The output of BoltFFI in boltffi.toml is a write: into another module it is a reference to its
// internal implementation, even into its dist/, which only that module makes (ADR 101, #1495)
test('the check of internal dependencies finds a boltffi.toml that writes into another module', () => {
  const dir = gitRepo('peta-internal-boltffi-', {
    'libs/core/Cargo.toml': '[package]\nname = "core"\n',
    'libs/core/boltffi.toml':
      '[targets.android]\noutput = "dist/android"\n\n[targets.apple]\noutput = "../../app/generated"\n\n[targets.wasm]\noutput = "../bridge/dist/wasm"\n\n[targets.csharp]\noutput = "dist/csharp/Core"\npackage_output = "../../loose/packages"\n',
    'libs/bridge/Cargo.toml': '[package]\nname = "bridge"\n',
    'app/package.json': '{}',
  });
  assert.deepEqual(internalDependencies(dir), [
    'libs/core/boltffi.toml: ../../app/generated (writes into app)',
    'libs/core/boltffi.toml: ../bridge/dist/wasm (writes into libs/bridge)',
    // A folder in no module is outside the crate too
    'libs/core/boltffi.toml: ../../loose/packages (writes outside libs/core)',
  ]);
});

// Appleのブリッジは、dist/appleに公開する。stickies-mac、outliner-ios、swift-sharedはそこからだけ読み、シェルはなければ作り方を添えて止まる（ADR 101、#1496、#1486）。
// The Apple bridges publish in their own dist/apple, on macOS: client-native-bridge the Swift types
// of the border (PetaTypes), client-shell-http and client-shell-embedded the core as an xcframework
// with the Swift that calls it (PetaCore). stickies-mac, outliner-ios and swift-shared read them
// only from there, nothing writes into swift-shared, and the shells stop with how to make them
// when they are not there (ADR 101, #1496, #1486)
test('the apple bridges publish in their dist, and stickies-mac, outliner-ios and swift-shared read only that', async () => {
  const steps = (job) => JOBS[job].steps.map((s) => [s.publish, s.os, s.ciOnly, s.cwd, s.needs, s.run]);
  const PUBLISHERS = {
    'client-native-bridge-apple': [
      'client/libs/client-native-bridge',
      'cargo run -q -p client-native-bridge --features facet_typegen --bin codegen -- swift dist/apple',
    ],
    'client-shell-http-apple': ['client/libs/client-shell-http', 'boltffi pack apple --release'],
    'client-shell-embedded-apple': ['client/libs/client-shell-embedded', './pack-apple.sh'],
  };
  for (const [job, [dir, run]] of Object.entries(PUBLISHERS)) {
    assert.equal(JOBS[job].dir, dir, job);
    assert.equal(JOBS[job].publishes, 'dist/apple', job);
    assert.deepEqual(JOBS[job].modules, [], job);
    // The hook on a Mac runs them, as it ran generate.sh, which built the same before. The job of
    // the core with the journal inside also tests journal-core on a disk that takes two
    // spellings for one name: the journal job runs on Linux only (#1658, 2026-12-11)
    const tests =
      job === 'client-shell-embedded-apple'
        ? [[undefined, 'darwin', undefined, 'journal', undefined, 'cargo test -p journal-core --lib path_mapper && cargo test -p journal-core --test it spelling_on_disk']]
        : [];
    assert.deepEqual(
      steps(job),
      [
        [true, 'darwin', undefined, undefined, undefined, 'rm -rf dist/apple'],
        [true, 'darwin', undefined, undefined, undefined, run],
        ...tests,
      ],
      job,
    );
  }
  for (const job of ['client-native-bridge-android', 'client-shell-embedded-android']) assert.equal(JOBS[job].publishes, 'dist/android', job);
  for (const crate of ['client-shell-http', 'client-shell-embedded']) {
    assert.match(read(`client/libs/${crate}/boltffi.toml`), /\[targets\.apple\]\n(?:#.*\n)*output = "dist\/apple\/PetaCore"\n/, crate);
  }
  assert.match(
    read('client/libs/client-shell-embedded/pack-apple.sh'),
    /\nIPHONEOS_DEPLOYMENT_TARGET=17\.0 MACOSX_DEPLOYMENT_TARGET=14\.0 boltffi pack apple --release\n/,
  );

  const native = 'client/apps/native-app';
  const types = '../../../libs/client-native-bridge/dist/apple/swift/PetaTypes';
  for (const [app, core] of [
    ['stickies-mac', 'client-shell-http'],
    ['outliner-ios', 'client-shell-embedded'],
  ]) {
    assert.deepEqual(
      JOBS[app].uses.filter((u) => u.startsWith('client/libs/')),
      ['client/libs/client-native-bridge/dist/apple/', `client/libs/${core}/dist/apple/`],
      app,
    );
    assert.equal(JOBS[app].steps[0].run, './generate.sh', app);
    assert.match(read(`${native}/${app}/generate.sh`), /\nnode "\$here\/border\.mjs"\n/, app);
    for (const file of ['generate.sh', 'debug.sh', 'release.sh']) {
      assert.doesNotMatch(read(`${native}/${app}/${file}`), /cargo|boltffi|swift-shared|libs\/client-/, `${app}/${file}`);
    }
    // With generated/ already there, the builds still stop with the hint when a dist/ is missing
    for (const file of ['debug.sh', 'release.sh']) {
      assert.match(
        read(`${native}/${app}/${file}`),
        /\nif \[ "\$generate" = yes \] \|\| \[ ! -d generated \]; then\n {4}\.\/generate\.sh\nelse\n {4}node border\.mjs --check\nfi\n/,
        `${app}/${file}`,
      );
    }
    const pkg = read(`${native}/${app}/Package.swift`);
    assert.ok(pkg.includes(`.package(path: "${types}")`), app);
    assert.ok(pkg.includes('.package(path: "generated/PetaCore")'), app);
    assert.doesNotMatch(pkg, /swift-shared\/generated/, app);

    const { DIST, checkBorder, copyBorder } = await import(`../${native}/${app}/border.mjs`);
    assert.equal(DIST.types, join(ROOT, 'client/libs/client-native-bridge/dist/apple'), app);
    assert.equal(DIST.core, join(ROOT, `client/libs/${core}/dist/apple`), app);
    const dir = tempFolder('peta-apple-border-');
    const dist = { types: join(dir, 'bridge'), core: join(dir, 'core') };
    const generated = join(dir, 'generated');
    assert.throws(
      () => copyBorder(dist, generated),
      (e) => e.message.includes(join(dist.types, 'swift', 'PetaTypes')) && e.message.includes('node scripts/checks.mjs run client-native-bridge-apple'),
      app,
    );
    assert.throws(() => checkBorder(dist), /client-native-bridge-apple/, app);
    mkdirSync(join(dist.types, 'swift', 'PetaTypes'), { recursive: true });
    assert.throws(() => checkBorder(dist), new RegExp(`${core}-apple`), app);
    assert.throws(
      () => copyBorder(dist, generated),
      (e) => e.message.includes(join(dist.core, 'PetaCore')) && e.message.includes(`node scripts/checks.mjs run ${core}-apple`),
      app,
    );
    mkdirSync(join(dist.core, 'PetaCore', 'Sources'), { recursive: true });
    writeFileSync(join(dist.core, 'PetaCore', 'Package.swift'), 'core');
    // The check copies nothing
    checkBorder(dist);
    assert.equal(existsSync(generated), false, app);
    mkdirSync(join(generated, 'PetaCore'), { recursive: true });
    writeFileSync(join(generated, 'PetaCore', 'Old.swift'), 'old');
    copyBorder(dist, generated);
    assert.equal(readFileSync(join(generated, 'PetaCore', 'Package.swift'), 'utf8'), 'core');
    assert.equal(existsSync(join(generated, 'PetaCore', 'Old.swift')), false);
    // The types are read where they are published: SwiftPM takes a package of one name from one place
    assert.equal(existsSync(join(generated, 'swift')), false);
  }

  // swift-shared builds on its own, with the types from the dist/ of the bridge
  const shared = read(`${native}/swift-shared/Package.swift`);
  assert.ok(shared.includes(`.package(path: "${types}")`));
  assert.doesNotMatch(shared, /generated/);
  assert.equal(existsSync(join(ROOT, native, 'swift-shared', '.gitignore')) && /generated/.test(read(`${native}/swift-shared/.gitignore`)), false);
});

// CIでは、Appleのブリッジのジョブが、macOSで公開し、dist/を同じ回のアーティファクトでstickies-macとoutliner-iosのジョブに渡す（ADR 101、#1496）。
// In the CI, the Apple bridges publish on macOS and hand their dist/ to the jobs of the shells as
// artifacts of the same run: stickies-mac in the pull requests, outliner-ios when it runs by hand
// with ios_only. The shells build no bridge (ADR 101, #1496)
test('the ci hands the dist of the apple bridges to stickies-mac and outliner-ios as artifacts', () => {
  const DIRS = {
    'client-native-bridge-apple': 'client/libs/client-native-bridge',
    'client-shell-http-apple': 'client/libs/client-shell-http',
    'client-shell-embedded-apple': 'client/libs/client-shell-embedded',
  };
  for (const [job, dir] of Object.entries(DIRS)) {
    const block = ciJob(job);
    assert.match(block, /\n {4}runs-on: macos-latest\n/, job);
    assert.match(block, new RegExp(`\\n {6}- run: node scripts/checks\\.mjs run ${job}\\n`), job);
    assert.ok(
      block.includes(`      - uses: actions/upload-artifact@v7\n        with:\n          name: ${job}-dist\n          path: ${dir}/dist\n          if-no-files-found: error\n`),
      job,
    );
    assert.match(ciJob('ci'), new RegExp(`needs: \\[[^\\]]*\\b${job}\\b`), job);
  }
  assert.doesNotMatch(ciJob('client-native-bridge-apple'), /boltffi/);
  for (const job of ['client-shell-http-apple', 'client-shell-embedded-apple']) {
    assert.match(ciJob(job), /cargo install boltffi_cli --version =0\.32\.1/, job);
  }
  assert.match(ciJob('client-shell-embedded-apple'), /\n {6}- run: rustup target add aarch64-apple-ios aarch64-apple-ios-sim\n/);
  for (const [app, jobs] of [
    ['stickies-mac', ['client-native-bridge-apple', 'client-shell-http-apple']],
    ['outliner-ios', ['client-native-bridge-apple', 'client-shell-embedded-apple']],
  ]) {
    const block = ciJob(app);
    for (const job of jobs) {
      const download = block.indexOf(`      - uses: actions/download-artifact@v8\n        with:\n          name: ${job}-dist\n          path: ${DIRS[job]}/dist\n`);
      assert.ok(download > 0, `${app}: ${job}`);
      assert.ok(download < block.indexOf(`node scripts/checks.mjs run ${app}`), `${app}: ${job}`);
    }
    assert.doesNotMatch(block, /boltffi|aarch64-apple-ios/, app);
  }
});

// C#のブリッジは、dist/csharpに公開する。stickies-winはそこからだけ読み、なければ作り方を添えて止まる（ADR 101、#1497）。
// The bridges of the Windows shell publish in their own dist/csharp, on Windows: client-native-bridge
// the C# types of the border (csharp/PetaTypes.csproj), client-shell-http the core as a library
// with the C# that calls it (PetaCore) and its NuGet package. stickies-win reads them only from
// there, and stops with how to make them when they are not there (ADR 101, #1497)
test('the csharp bridges publish in their dist, and stickies-win reads only that', async () => {
  const steps = (job) => JOBS[job].steps.map((s) => [s.publish, s.os, s.ciOnly, s.cwd, s.needs, s.run]);
  // The PowerShell scripts are checked out with CRLF (.gitattributes)
  const lf = (path) => read(path).replace(/\r\n/g, '\n');
  const PUBLISHERS = {
    'client-native-bridge-csharp': [
      'client/libs/client-native-bridge',
      [
        `pwsh -NoProfile -Command "if (Test-Path dist/csharp) { Remove-Item dist/csharp -Recurse -Force }"`,
        'cargo run -q -p client-native-bridge --features facet_typegen --bin codegen -- csharp dist/csharp',
      ],
    ],
    'client-shell-http-csharp': ['client/libs/client-shell-http', ['pwsh -NoProfile -File pack-csharp.ps1']],
  };
  for (const [job, [dir, runs]] of Object.entries(PUBLISHERS)) {
    assert.equal(JOBS[job].dir, dir, job);
    assert.equal(JOBS[job].publishes, 'dist/csharp', job);
    assert.deepEqual(JOBS[job].modules, [], job);
    // The hook on Windows runs them, as it ran generate.ps1, which built the same before
    assert.deepEqual(
      steps(job),
      runs.map((run) => [true, 'win32', undefined, undefined, undefined, run]),
      job,
    );
  }
  assert.match(
    read('client/libs/client-shell-http/boltffi.toml'),
    /\[targets\.csharp\]\n(?:.*\n)*?output = "dist\/csharp\/PetaCore"\npackage_output = "dist\/csharp\/packages"\n/,
  );
  // The core is packed with the x64 Rust, as the app is built for win-x64 only, on an ARM64 PC too
  const pack = lf('client/libs/client-shell-http/pack-csharp.ps1');
  for (const part of [
    "Remove-Item 'dist/csharp' -Recurse -Force",
    "'lib/rustlib/x86_64-pc-windows-msvc/bin'",
    '$env:RUSTUP_TOOLCHAIN = "$($Matches[1])-x86_64-pc-windows-msvc"',
    "[System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture -eq 'Arm64'",
    'boltffi pack csharp --release',
  ]) {
    assert.ok(pack.includes(part), part);
  }
  assert.ok(pack.indexOf('Remove-Item') < pack.indexOf('boltffi pack'));
  assert.ok(pack.indexOf('RUSTUP_TOOLCHAIN') < pack.indexOf('boltffi pack'));

  const app = 'client/apps/native-app/stickies-win';
  assert.deepEqual(
    JOBS['stickies-win'].uses.filter((u) => u.startsWith('client/libs/')),
    ['client/libs/client-native-bridge/dist/csharp/', 'client/libs/client-shell-http/dist/csharp/'],
  );
  assert.equal(JOBS['stickies-win'].steps[0].run, 'pwsh -NoProfile -File generate.ps1');
  assert.match(read(`${app}/generate.sh`), /\nnode "\$here\/border\.mjs"\n/);
  assert.match(lf(`${app}/generate.ps1`), /\nnode \(Join-Path \$PSScriptRoot 'border\.mjs'\)\nexit \$LASTEXITCODE\n/);
  for (const file of ['generate.sh', 'generate.ps1', 'debug.ps1', 'release.ps1', 'debug.sh', 'release.sh']) {
    assert.doesNotMatch(lf(`${app}/${file}`), /cargo|boltffi|rustc|RUSTUP|libs\/client-/, file);
  }
  // With generated/ already there, the builds still stop with the hint when a dist/ is missing
  for (const file of ['debug.ps1', 'release.ps1']) {
    assert.ok(
      lf(`${app}/${file}`).includes(
        `if ($Generate -or -not (Test-Path "$here/generated")) {\n    & "$here/generate.ps1"\n    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }\n}\nelse {\n    node "$here/border.mjs" --check\n    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }\n}\n`,
      ),
      file,
    );
  }
  const csproj = read(`${app}/PetaBorder/PetaBorder.csproj`);
  assert.ok(csproj.includes('<ProjectReference Include="..\\generated\\csharp\\PetaTypes.csproj" />'));
  assert.ok(csproj.includes('<ProjectReference Include="..\\generated\\PetaCore\\BoltFFI.CSharp.csproj" />'));
  assert.doesNotMatch(csproj, /libs/);

  const { DIST, checkBorder, copyBorder } = await import(`../${app}/border.mjs`);
  assert.equal(DIST.types, join(ROOT, 'client/libs/client-native-bridge/dist/csharp'));
  assert.equal(DIST.core, join(ROOT, 'client/libs/client-shell-http/dist/csharp'));
  const dir = tempFolder('peta-csharp-border-');
  const dist = { types: join(dir, 'bridge'), core: join(dir, 'core') };
  const generated = join(dir, 'generated');
  assert.throws(
    () => copyBorder(dist, generated),
    (e) => e.message.includes(join(dist.types, 'csharp')) && e.message.includes('node scripts/checks.mjs run client-native-bridge-csharp'),
  );
  mkdirSync(join(dist.types, 'csharp'), { recursive: true });
  writeFileSync(join(dist.types, 'csharp', 'PetaTypes.csproj'), 'types');
  assert.throws(
    () => checkBorder(dist),
    (e) => e.message.includes(join(dist.core, 'PetaCore')) && e.message.includes('node scripts/checks.mjs run client-shell-http-csharp'),
  );
  mkdirSync(join(dist.core, 'PetaCore'), { recursive: true });
  writeFileSync(join(dist.core, 'PetaCore', 'BoltFFI.CSharp.csproj'), 'core');
  mkdirSync(join(dist.core, 'packages'), { recursive: true });
  // The check copies nothing
  checkBorder(dist);
  assert.equal(existsSync(generated), false);
  mkdirSync(join(generated, 'PetaCore'), { recursive: true });
  writeFileSync(join(generated, 'PetaCore', 'Old.cs'), 'old');
  copyBorder(dist, generated);
  assert.equal(readFileSync(join(generated, 'csharp', 'PetaTypes.csproj'), 'utf8'), 'types');
  assert.equal(readFileSync(join(generated, 'PetaCore', 'BoltFFI.CSharp.csproj'), 'utf8'), 'core');
  assert.equal(existsSync(join(generated, 'PetaCore', 'Old.cs')), false);
  // The NuGet package is not used
  assert.equal(existsSync(join(generated, 'packages')), false);
});

// CIでは、C#のブリッジのジョブが、Windowsで公開し、dist/を同じ回のアーティファクトでstickies-winのジョブに渡す（ADR 101、#1497）。
// In the CI, the bridges of the Windows shell publish on Windows and hand their dist/ to the job of
// stickies-win as artifacts of the same run. stickies-win builds no bridge, and memoview-win uses
// none (ADR 101, #1497)
test('the ci hands the dist of the csharp bridges to stickies-win as artifacts', () => {
  const DIRS = {
    'client-native-bridge-csharp': 'client/libs/client-native-bridge',
    'client-shell-http-csharp': 'client/libs/client-shell-http',
  };
  const block = ciJob('stickies-win');
  for (const [job, dir] of Object.entries(DIRS)) {
    const own = ciJob(job);
    assert.match(own, /\n {4}runs-on: windows-latest\n/, job);
    assert.match(own, new RegExp(`\\n {6}- run: node scripts/checks\\.mjs run ${job}\\n`), job);
    assert.ok(
      own.includes(`      - uses: actions/upload-artifact@v7\n        with:\n          name: ${job}-dist\n          path: ${dir}/dist\n          if-no-files-found: error\n`),
      job,
    );
    assert.match(ciJob('ci'), new RegExp(`needs: \\[[^\\]]*\\b${job}\\b`), job);
    const download = block.indexOf(`      - uses: actions/download-artifact@v8\n        with:\n          name: ${job}-dist\n          path: ${dir}/dist\n`);
    assert.ok(download > 0, job);
    assert.ok(download < block.indexOf('node scripts/checks.mjs run stickies-win'), job);
  }
  assert.doesNotMatch(ciJob('client-native-bridge-csharp'), /boltffi/);
  assert.match(ciJob('client-shell-http-csharp'), /cargo install boltffi_cli --version =0\.32\.1/);
  assert.doesNotMatch(block, /boltffi|workspaces: \|\n {12}journal\n {12}client/);
  assert.match(block, /\n {10}workspaces: journal\n/);
  assert.deepEqual(JOBS['memoview-win'].uses, undefined);
  assert.doesNotMatch(ciJob('memoview-win'), /download-artifact/);
});
