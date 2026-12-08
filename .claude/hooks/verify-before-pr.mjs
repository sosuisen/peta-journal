// A PreToolUse hook of Claude Code. Before a pull request is created, it runs the checks of the CI
// (scripts/checks.mjs) for the jobs that the branch changes. A failed check stops the creation.
//
// Why a hook: the CI runs only after the pull request is made. The hook finds a failure before
// it is made, without waiting for the CI. The required `ci` check of the CI is what proves that
// every job passed on every OS (ADR 086), but for a beta job, which nothing runs (ADR 092).
//
// - Only a pull request of this repository is checked (#1295): the one that the command names
//   (`-R`, `--repo`, GH_REPO, the path of gh api), or else the one of the folder where gh runs.
//   That folder is the folder of the session after each `cd` of the command, and its checkout is
//   the one checked.
// - The changes are those of the commits since the base branch (`--base`, or main).
// - A job that passed on the same commit is not run again. The marks are in .git/peta-verify/.
// - Only the steps that this machine can run are run. A step for another OS is skipped, and so is
//   a step that touches the screen (`screen: true`): the developer could not use the PC meanwhile.
//   A step left to the CI (`ciOnly: true`: too heavy for the hook, or faster in the CI) is skipped
//   too: `screen: false` skips both, as `runJob` takes `ciOnly` from `screen`. No step runs on the
//   Mac of the developer. A skipped step does not stop the pull request, as the CI runs it. A
//   program that is not set up stops it.
// - The answer has one line for each job: how many of its steps ran here, of what kinds, and how
//   many it left to the CI. A job of which no step that builds or tests its code ran is not said
//   to have passed (#1648): on Linux, outliner-android ran only the test of its coverage.mjs, and
//   was called passed while its Kotlin did not compile. A mark holds the steps that ran and those
//   that were skipped, and only this hook reads it.
// - A hook that throws lets the command run: Claude Code does not take a crash as a "no". So an
//   error in the checks answers "deny", and the pull request waits until it is fixed.
// - Claude Code lets the command run when a hook fails or times out, unless the hook sets
//   `onFailure: "block"` (.claude/settings.json), or exits with 2 (#1819). So every end but an
//   answer exits with 2: an input that is not JSON, an error, a promise that never settles. Checks
//   that run past DEADLINE are stopped with a "deny", before the timeout of the setting, for a
//   Claude Code too old to read `onFailure`. The programs that the steps started are not stopped.
// - The newer of main and the branch is used, for every file of the checks (VERIFICATION).
//   Claude Code runs this script from the checkout where it started, which must be on main. So a
//   branch made before the hook still gets it. When main changed a file of the checks after the
//   branch left it, the hook stops until the branch takes main in. Then the branch has the newest
//   files, and its hook and its list of checks run. So a job that the branch adds runs too.
// - A beta job is not run, whatever files changed (ADR 092). The answer names it in one line, so
//   that its silence is not taken for a pass.
// - docs/plans.md is put back to its gear lines (the leading `YYYY-MM-DD ギア…` lines, kept byte for
//   byte), committed in one line and pushed to the upstream of the branch, without force, before
//   the checks (#1361). Else the test list of a merged branch stays on main, and the branches
//   that go on side by side change the same lines. A file of gear lines alone, or none, is left
//   as it is; a file with no gear line too, and the answer says why. A branch with no upstream,
//   or a push that fails, stops the pull request; the commit of a failed push is taken back, so
//   that the next try does it again.

import { execFileSync, spawnSync } from 'node:child_process';
import { appendFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

// `gh pr create`, or a pull request made through the REST API: a POST to `.../pulls`. gh api
// sends a POST when it is given fields, unless the method says otherwise. A GET of the list of
// pull requests is not one, with a query (`pulls?head=...`) or without
// Only a part of the command that runs gh counts: the same words in a quoted text (a commit
// message, a pattern of grep) or in the body of a here-document run nothing (#1317).
function createsPr({ runs, text }) {
  if (/^gh\s+pr\s+create\b/.test(runs)) return true;
  if (!/^gh\s+api\b/.test(runs) || !/\/pulls(?=["'\s]|$)/.test(text)) return false;
  const method = text.match(/(?:-X|--method)[\s=]*["']?(\w+)/)?.[1]?.toUpperCase();
  if (method) return method === 'POST';
  return /\s(?:-f|-F|--field|--raw-field|--input)(?=[\s=])/.test(text);
}

// Where the pull request of the part `made` of a command goes (#1295): the folder where gh runs,
// and the repository on GitHub, as `owner/name` in lower case. The repository is the one that the
// command names, or else the one of the folder. Undefined when there is none: gh fails then
function targetOf(parts, made, cwd) {
  const folder = folderOf(parts.slice(0, made), cwd);
  return { folder, repository: namedRepository(parts[made]) ?? repositoryOf(folder) };
}

// The folder where a command runs: the folder of the session, moved by each `cd` or `pushd` before
// it. A folder that is not there is passed over, as `cd` fails and the rest is not run
function folderOf(parts, cwd) {
  let folder = cwd;
  for (const { runs, text } of parts) {
    if (!/^(?:cd|pushd)\s+\S/.test(runs)) continue;
    let to = text.trim().replace(/^(?:cd|pushd)\s+/, '').replace(/^(["'])(.*)\1$/, '$2');
    if (to.startsWith('~')) to = homedir() + to.slice(1);
    // Git Bash on Windows writes C:\x as /c/x
    if (process.platform === 'win32') to = to.replace(/^\/([a-zA-Z])(?=\/|$)/, '$1:');
    const next = resolve(folder, to);
    if (existsSync(next)) folder = next;
  }
  return folder;
}

// The repository that a command names: `-R` or `--repo` of gh pr create, the path of gh api, or
// GH_REPO, in the command or around it. A path with `{owner}/{repo}` names that of the folder
function namedRepository({ runs, text }) {
  const flag = text.match(/\s(?:-R|--repo)[\s=]+["']?([^\s"']+)/)?.[1];
  const path = /^gh\s+api\b/.test(runs) ? text.match(/repos\/([^/\s"'{}]+\/[^/\s"'{}]+)\/pulls/)?.[1] : undefined;
  const env = text.match(/^\s*(?:[A-Za-z_]\w*=\S*\s+)*?GH_REPO=["']?([^\s"']+)/)?.[1] ?? process.env.GH_REPO;
  return nameOf(flag ?? path ?? env);
}

// The repository that gh takes for a folder: the remote chosen by `gh repo set-default`, else the
// first of upstream, github and origin, else the first remote. The URL is read as written: git
// would give the one that `insteadOf` makes of it
function repositoryOf(folder) {
  const config = (key) => {
    const r = spawnSync('git', ['config', '--get', key], { cwd: folder, encoding: 'utf8' });
    return r.status === 0 ? r.stdout.trim() : undefined;
  };
  const listed = spawnSync('git', ['remote'], { cwd: folder, encoding: 'utf8' });
  if (listed.status !== 0) return undefined;
  const remotes = listed.stdout.split('\n').map((s) => s.trim()).filter(Boolean);
  for (const remote of remotes) {
    const resolved = config(`remote.${remote}.gh-resolved`);
    if (resolved === 'base') return nameOf(config(`remote.${remote}.url`));
    if (resolved) return nameOf(resolved);
  }
  const remote = ['upstream', 'github', 'origin'].find((r) => remotes.includes(r)) ?? remotes[0];
  return remote === undefined ? undefined : nameOf(config(`remote.${remote}.url`));
}

// `owner/name` in lower case, from `owner/name`, `host/owner/name` or the URL of a remote
function nameOf(given) {
  const name = given?.replace(/\.git$/, '').split(/[/:\\]/).filter(Boolean).slice(-2);
  return name?.length === 2 ? name.join('/').toLowerCase() : undefined;
}

// The simple commands of a shell command line. `runs` is the command with its leading variable
// assignments left out and every quoted text blanked, so it starts with what runs; `text` is the
// same part as it was written, quotes and all, for the arguments of gh api
function commandParts(command) {
  const blanked = blankTexts(command);
  const parts = [];
  let start = 0;
  for (let i = 0; i <= blanked.length; i++) {
    if (i < blanked.length && !/[\n|;&()]/.test(blanked[i])) continue;
    const runs = blanked.slice(start, i);
    const lead = runs.match(/^\s*(?:[A-Za-z_]\w*=(?:"[^"]*"|'[^']*'|\S)*\s+)*/)[0].length;
    parts.push({ runs: runs.slice(lead), text: command.slice(start, i) });
    start = i + 1;
  }
  return parts;
}

// The command with the inside of each quoted text and the body of each here-document turned into
// spaces, so that every place keeps its index. A command substitution `$(...)` inside double
// quotes still runs, so it is kept
function blankTexts(command) {
  const out = [...command];
  const blank = (from, to) => {
    for (let k = from; k < to; k++) if (out[k] !== '\n') out[k] = ' ';
  };
  const heredocs = [];
  let i = 0;
  while (i < command.length) {
    const c = command[i];
    if (c === '\\') {
      i += 2;
    } else if (c === "'") {
      const end = command.indexOf("'", i + 1);
      const close = end < 0 ? command.length : end;
      blank(i + 1, close);
      i = close + 1;
    } else if (c === '"') {
      let j = i + 1;
      let from = j;
      while (j < command.length && command[j] !== '"') {
        if (command[j] === '\\') {
          j += 2;
        } else if (command.startsWith('$(', j)) {
          blank(from, j);
          // From the parenthesis after `$`, up to the one that closes it
          j++;
          let depth = 0;
          do {
            if (command[j] === '(') depth++;
            else if (command[j] === ')') depth--;
            j++;
          } while (j < command.length && depth > 0);
          from = j;
        } else {
          j++;
        }
      }
      blank(from, Math.min(j, command.length));
      i = j + 1;
    } else if (command.startsWith('<<', i) && command[i + 2] !== '<') {
      const word = command.slice(i + 2).match(/^(-?)\s*(["']?)(\w+)\2/);
      if (word) {
        heredocs.push({ end: word[3], tabs: word[1] === '-' });
        i += 2 + word[0].length;
      } else {
        i += 2;
      }
    } else if (c === '\n' && heredocs.length > 0) {
      // The bodies start on the next line, one after another, each up to its line of the end word
      let line = i + 1;
      for (const { end, tabs } of heredocs.splice(0)) {
        while (line < command.length) {
          const next = command.indexOf('\n', line);
          const stop = next < 0 ? command.length : next;
          const body = command.slice(line, stop);
          blank(line, stop);
          line = stop + 1;
          if ((tabs ? body.replace(/^\t+/, '') : body) === end) break;
        }
      }
      // On to the line break after the last body: the bodies are done, so it is passed next
      i = line - 1;
    } else {
      i++;
    }
  }
  return out.join('');
}

// Claude Code takes only exit code 2 as a "no" from a hook that gives no answer. An answer exits
// with 0 (`answer`); any other end becomes 2. Set first, so that it holds for every end (#1819)
process.on('exit', (code) => {
  if (code === 0 || code === 2) return;
  process.stderr.write(`PRの前の検証が、答えを出さずに終わりました（終了コード${code}）。PRを止めます。\n`);
  process.exitCode = 2;
});

// How long the checks may run, in seconds: a minute less than the timeout in .claude/settings.json
const DEADLINE = Number(process.env.PETA_VERIFY_DEADLINE || 3540);

const lf = (s) => s.replace(/\r\n/g, '\n').trim();
// The code that runs. It is read first: a pull of the checkout while the hook runs must not hide
// that this code is older than main
const running = lf(readFileSync(fileURLToPath(import.meta.url), 'utf8'));

const input = JSON.parse(readFileSync(0, 'utf8'));
const command = input.tool_input?.command ?? '';
const parts = commandParts(command);
const made = parts.findIndex(createsPr);
if (made < 0) process.exit(0);

// From here on, an error stops the pull request. Before here, it would stop every command
process.on('uncaughtException', (e) => {
  answer('deny', `PRの前の検証が、エラーで止まりました。直してから、PRを作り直してください。\n${e?.stack ?? e}`);
});
// Unref: checks that leave nothing to run end the process, and the exit code says so
const started = Date.now();
setTimeout(() => {
  answer('deny', `PRの前の検証が、持ち時間（${DEADLINE}秒）を過ぎても終わりませんでした。PRを止めます。ログを見て、止まった段を確かめてください。`);
}, DEADLINE * 1000).unref();

// The checkout of this hook. Its repository is the one that the checks are for
const HOOK_ROOT = resolve(fileURLToPath(import.meta.url), '..', '..', '..');
const target = targetOf(parts, made, input.cwd ?? process.cwd());
const ours = repositoryOf(HOOK_ROOT);
// A pull request of another repository is not checked against this one (#1295). When this
// checkout has no remote to tell, every pull request is checked, as before
if (target.repository === undefined || (ours !== undefined && target.repository !== ours)) process.exit(0);

const git = (cwd, ...args) => execFileSync('git', args, { cwd, encoding: 'utf8' }).trim();

function answer(decision, reason, context) {
  // On a pass, no decision is given: the usual permission rules still ask about the command
  const out = { hookSpecificOutput: { hookEventName: 'PreToolUse' } };
  if (decision) out.hookSpecificOutput.permissionDecision = decision;
  if (reason) out.hookSpecificOutput.permissionDecisionReason = reason;
  if (context) out.hookSpecificOutput.additionalContext = context;
  console.log(JSON.stringify(out));
  process.exit(0);
}

let root;
try {
  root = git(target.folder, 'rev-parse', '--show-toplevel');
} catch {
  process.exit(0); // not in a repository: nothing to check
}

if (git(root, 'status', '--porcelain')) {
  answer('deny', '検証の前に、作業ツリーの変更をコミットしてください。検証は、PRに入るコミットに対して行います。');
}

const base = command.match(/(?:--base|-B)[\s=]+["']?([\w./-]+)/)?.[1] ?? 'main';
try {
  execFileSync('git', ['fetch', '-q', 'origin', base], { cwd: root, stdio: 'ignore' });
} catch {
  // Offline: the last fetched base is used
}
// The files of the checks: the hook, its setting, the list of checks, and the tests that guard it
const VERIFICATION = ['.claude/hooks/', '.claude/settings.json', 'scripts/'];
const HOOK = '.claude/hooks/verify-before-pr.mjs';
const PLANS = 'docs/plans.md';
// Set when the hook of main hands the work to the newer hook of the branch
const HANDED = 'PETA_VERIFY_HANDED';

if (!process.env[HANDED]) {
  // This script is read from the checkout where Claude Code started, on main. A checkout not
  // pulled would run an old hook, so the hook stops until it is pulled
  try {
    execFileSync('git', ['fetch', '-q', 'origin', 'main'], { cwd: HOOK_ROOT, stdio: 'ignore' });
  } catch {
    // Offline: the last fetched main is used
  }
  let onMain;
  try {
    onMain = lf(git(HOOK_ROOT, 'show', `origin/main:${HOOK}`));
  } catch {
    onMain = undefined; // not on main yet
  }
  if (onMain !== undefined && onMain !== running) {
    answer('deny', `検証のスクリプトが、origin/mainと違います（${HOOK}）。${HOOK_ROOT}でmainをpullしてから、PRを作り直してください。`);
  }

  // The files of the checks that main changed after the branch left it
  const fork = git(root, 'merge-base', 'origin/main', 'HEAD');
  const newerOnMain = git(root, 'diff', '--name-only', fork, 'origin/main', '--', ...VERIFICATION)
    .split('\n')
    .filter(Boolean);
  if (newerOnMain.length > 0) {
    answer(
      'deny',
      `mainの検証のファイルが、このブランチより新しくなっています（${newerOnMain.join('、')}）。mainを取り込んでから、PRを作り直してください。`,
    );
  }

  // The branch changed the hook: its hook is the newer one, and does the work
  const branchHook = join(root, HOOK);
  if (lf(readFileSync(branchHook, 'utf8')) !== running) {
    // The timer above cannot fire while this waits: the hook of the branch is given what is left
    // of the deadline, and is stopped after it, a little later, if it is too old to keep it
    const left = Math.max(1, DEADLINE - Math.floor((Date.now() - started) / 1000));
    const r = spawnSync(process.execPath, [branchHook], {
      input: JSON.stringify(input),
      encoding: 'utf8',
      env: { ...process.env, [HANDED]: '1', PETA_VERIFY_DEADLINE: String(left) },
      timeout: (left + 30) * 1000,
    });
    if (r.status !== 0) {
      answer('deny', `このブランチのフック（${HOOK}）が失敗しました。\n${(r.stderr ?? '').slice(-2000)}`);
    }
    process.stdout.write(r.stdout);
    process.exit(0);
  }
}

// Each step that needs no checks to run is told before the result of the checks
const notices = [putPlansBack()].filter(Boolean);

// Puts docs/plans.md back to its gear lines, commits it and pushes it, so that the test list of
// the branch does not stay on main after the merge (the developer decided, 2026-11-29, #1361).
// It comes after the checks of main and the handover: a branch behind main is stopped first, with
// nothing done, and only one hook does it. It comes before the files are read, so that the jobs
// are picked from the diff without it and run on the new commit. Returns what it tells, if any
function putPlansBack() {
  const path = join(root, PLANS);
  if (!existsSync(path)) return undefined;
  const plans = readFileSync(path, 'utf8');
  const gear = plans.match(/^(?:\d{4}-\d{2}-\d{2} ギア.*(?:\r?\n|$))+/)?.[0];
  if (gear === undefined) {
    // Writing the file empty would lose the gear, which only the developer knows
    return `${PLANS}の先頭にギアの行がないので、戻す先が分からず、そのままにしました。ギアの行を1行目に書いてください。`;
  }
  if (gear === plans) return undefined;
  // Asked first, so that a branch without one is stopped with no commit made
  const upstream = upstreamOf(root);
  if (!upstream) {
    answer(
      'deny',
      `${PLANS}をギアの行だけに戻してpushしようとしましたが、このブランチには上流がありません。git push -u origin <ブランチ> を、PRを作るコマンドとは別に実行してから、PRを作り直してください。`,
    );
  }
  writeFileSync(path, gear);
  git(root, 'commit', '-q', '-m', `docs: put ${PLANS} back to the gear lines before the pull request`, '--', PLANS);
  // No force: a branch that moved on the remote is taken in by the developer
  const push = spawnSync('git', ['push', '-q', upstream.remote, `HEAD:${upstream.merge}`], { cwd: root, encoding: 'utf8' });
  if (push.status !== 0) {
    // A commit left here would look done the next time, and the pull request would go without it
    git(root, 'reset', '-q', '--keep', 'HEAD~1');
    answer(
      'deny',
      `${PLANS}をギアの行だけに戻すコミットの、pushに失敗しました（${upstream.remote} ${upstream.merge}）。コミットは取り消しました。上流を取り込むなどしてpushできるようにしてから、PRを作り直してください。\n${(push.stderr ?? '').slice(-2000)}`,
    );
  }
  return `${PLANS}を、ギアの行だけに戻し、コミットしてpushしました（${git(root, 'rev-parse', '--short', 'HEAD')}）。`;
}

// The remote and the ref that the branch pushes to, or undefined for a detached HEAD or a branch
// with no upstream. The ref is named, as `git push` alone refuses a branch of another name
function upstreamOf(dir) {
  try {
    const branch = git(dir, 'symbolic-ref', '--short', 'HEAD');
    return {
      remote: git(dir, 'config', '--get', `branch.${branch}.remote`),
      merge: git(dir, 'config', '--get', `branch.${branch}.merge`),
    };
  } catch {
    return undefined;
  }
}

// The list of checks of the branch. It is the newest: main has none newer (above)
const { JOBS, jobsFor, betaLeftOut, runJob, logFileFor, reportOf } = await import(pathToFileURL(join(root, 'scripts', 'checks.mjs')).href);

const files = git(root, 'diff', '--name-only', `origin/${base}...HEAD`).split('\n').filter(Boolean);
const jobs = jobsFor(files);
if (jobs.length === 0) {
  if (notices.length > 0) answer(undefined, undefined, notices.join('\n'));
  process.exit(0);
}
// The beta jobs that the files touch: neither this hook nor the CI runs them (ADR 092)
const beta = betaLeftOut(files);
const betaNotice =
  beta.length === 0
    ? []
    : [
        `betaのジョブは、フックもCIも回しません（ADR 092）: ${beta.join('、')}。通ったことにはなりません。そのモジュールを変えたPRでは、${beta.map((name) => `node scripts/checks.mjs run ${name}`).join('、')} を手で回し、結果をPRの本文に書いてください。`,
      ];

const head = git(root, 'rev-parse', 'HEAD');
// Each step writes its output here as it comes (`node scripts/checks.mjs log` prints the path)
const logFile = logFileFor(root);
const marks = dirname(logFile);
mkdirSync(marks, { recursive: true });

const skipped = [];
const lines = [];
for (const name of jobs) {
  const mark = join(marks, `${name}-${head}`);
  const kept = existsSync(mark) ? JSON.parse(readFileSync(mark, 'utf8')) : undefined;
  // A mark of an older hook has no steps that ran, and cannot tell whether the job built or
  // tested anything: the job runs again
  if (Array.isArray(kept?.ran) && Array.isArray(kept?.skipped)) {
    lines.push(reportOf(name, kept));
    skipped.push(...kept.skipped.map((x) => ({ job: name, ...x })));
    continue;
  }
  appendFileSync(logFile, `\n### ${name}\n`);
  // No other machine, and no step that touches the screen: the CI runs them (ADR 086)
  const result = await runJob(name, { root, screen: false, log: (s) => appendFileSync(logFile, s) });
  if (result.failed) {
    answer(
      'deny',
      [
        `CIと同じ検証が、${name}（${JOBS[name].dir}）で失敗しました。直してから、PRを作り直してください。`,
        `失敗した段: ${result.failed.step}`,
        `全体のログ: ${logFile}`,
        '',
        result.failed.tail,
      ].join('\n'),
    );
  }
  // A result in another shape is not a pass, and leaves no mark: the job runs again next time
  if (!Array.isArray(result?.ran) || !Array.isArray(result?.skipped)) {
    throw new Error(`${name}の結果の形が違います: ${JSON.stringify(result)}`);
  }
  writeFileSync(mark, JSON.stringify({ ran: result.ran, skipped: result.skipped }));
  lines.push(reportOf(name, result));
  skipped.push(...result.skipped.map((s) => ({ job: name, ...s })));
}

const done = [...notices, 'CIと同じ検証の、ジョブごとの結果です。', ...lines, ...betaNotice].join('\n');
if (skipped.length === 0) answer(undefined, undefined, done);
answer(
  undefined,
  undefined,
  [
    done,
    '次の段は、この機械では回していません。PRのCIが回し、必須のciのチェックが結果を確かめます。PRを作ったら、CIの結果を確かめてください。',
    ...skipped.map((s) => `- ${s.job}: ${s.step}（${s.why}）`),
  ].join('\n'),
);
