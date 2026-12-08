// Tests of the hook before a pull request (.claude/hooks/verify-before-pr.mjs). Each test builds
// a small repository with a remote, a checkout on main where the hook runs, and a branch. The
// list of checks there is a stub that writes the jobs it runs to a file.
//
// The hook must use the newer of main and the branch, for every file of the checks.

import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { appendFileSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { pathToFileURL } from 'node:url';
import { ROOT, logFileFor } from './checks.mjs';
import { tempFolder } from './temp-folder.mjs';

const HOOK = '.claude/hooks/verify-before-pr.mjs';

// The real list of checks, for what the stubs take from it
const CHECKS = JSON.stringify(pathToFileURL(join(ROOT, 'scripts', 'checks.mjs')).href);

// A list of checks with one job per entry of `jobs`. Each run appends the name of the job to RAN,
// and runs one test. `beta` are the jobs that it leaves out as beta. The lines of the answer come
// from the real list of checks
const stub = (jobs, beta = []) => `import { appendFileSync } from 'node:fs';
export { reportOf } from ${CHECKS};
export const JOBS = ${JSON.stringify(Object.fromEntries(jobs.map((j) => [j, { dir: '.' }])))};
export const jobsFor = () => Object.keys(JOBS);
export const betaLeftOut = () => ${JSON.stringify(beta)};
export const logFileFor = () => process.env.RAN + '.log';
export function runJob(name) {
  appendFileSync(process.env.RAN, name + '\\n');
  return { ran: [{ step: 'test', does: 'test' }], skipped: [] };
}
`;

function git(cwd, ...args) {
  return execFileSync('git', ['-c', 'user.name=test', '-c', 'user.email=test@example.com', ...args], {
    cwd,
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'ignore'],
  }).trim();
}

function write(dir, path, text) {
  mkdirSync(dirname(join(dir, path)), { recursive: true });
  writeFileSync(join(dir, path), text);
}

// The name on GitHub of the repository of the tests
const NAME = 'o/r';

// A clone of `remote` that knows it by its name on GitHub, as a real checkout does: git takes the
// URL of GitHub to the folder of the remote
function clone(remote, dir, name = NAME) {
  git(dirname(dir), 'clone', '-q', remote, dir);
  const url = `https://github.com/${name}.git`;
  git(dir, 'config', `url.${remote}.insteadOf`, url);
  git(dir, 'remote', 'set-url', 'origin', url);
}

// A remote with main, a checkout of main (where Claude Code started) and a branch of it
function repository() {
  const tmp = tempFolder('peta-hook-');
  const remote = join(tmp, 'remote.git');
  const main = join(tmp, 'main');
  const branch = join(tmp, 'branch');
  git(tmp, 'init', '-q', '--bare', '-b', 'main', remote);
  clone(remote, main);
  git(main, 'checkout', '-q', '-b', 'main');
  write(main, HOOK, readFileSync(join(ROOT, HOOK), 'utf8'));
  write(main, 'scripts/checks.mjs', stub(['old']));
  write(main, 'app.txt', 'one\n');
  commit(main, 'start');
  git(main, 'push', '-q', 'origin', 'main');
  clone(remote, branch);
  git(branch, 'checkout', '-q', '-b', 'feature');
  write(branch, 'app.txt', 'two\n');
  commit(branch, 'change the app');
  return { tmp, main, branch, ran: join(tmp, 'ran.txt') };
}

function commit(dir, message) {
  git(dir, 'add', '-A');
  git(dir, 'commit', '-q', '-m', message);
}

// Runs the hook of main for `command` in the branch, or in `cwd`. Returns how the process ended.
// `input` is what the hook reads instead of the command, and `env` adds to its variables
function runHookProcess({ main, branch, ran }, command, cwd = branch, { input, env = {} } = {}) {
  return spawnSync(process.execPath, [join(main, HOOK)], {
    input: input ?? JSON.stringify({ tool_input: { command }, cwd }),
    encoding: 'utf8',
    env: {
      ...process.env,
      RAN: ran,
      PETA_VERIFY_HANDED: '',
      // The hook commits docs/plans.md, and a machine of the CI may have no name for git
      GIT_AUTHOR_NAME: 'test',
      GIT_AUTHOR_EMAIL: 'test@example.com',
      GIT_COMMITTER_NAME: 'test',
      GIT_COMMITTER_EMAIL: 'test@example.com',
      ...env,
    },
    // A hook that never ends fails the test, instead of holding it
    timeout: 60000,
  });
}

// Runs the hook of main for `command` in the branch, or in `cwd`. Returns the answer of the hook
function runHook(repo, command = 'gh pr create', cwd = repo.branch, options = {}) {
  const { ran } = repo;
  const r = runHookProcess(repo, command, cwd, options);
  assert.equal(r.status, 0, r.stderr);
  const out = r.stdout.trim() ? JSON.parse(r.stdout).hookSpecificOutput : {};
  return { ...out, ran: existsSync(ran) ? readFileSync(ran, 'utf8').split('\n').filter(Boolean) : [] };
}

// Whether the hook answered `command`: a command it lets pass gets no answer at all
const answeredBy = (repo, command, cwd) => Object.keys(runHook(repo, command, cwd)).some((k) => k !== 'ran');

// フックは、PRを作るコマンドの前にだけ動く。PRの一覧や1つのPRを読むGETや、PRを作らないほかのPOSTやPATCHでは動かない。
test('the hook runs before a command that makes a pull request, and not before one that reads them or makes none', () => {
  const repo = repository();
  const makes = [
    'gh pr create --base main',
    'gh api -X POST repos/o/r/pulls -f title=x',
    'gh api repos/o/r/pulls -f title=x -F "body=@pr.md"',
    'gh api --method=post "repos/o/r/pulls" --input body.json',
    'git push && gh api repos/o/r/pulls -f title=x',
  ];
  const reads = [
    'gh api "repos/o/r/pulls?head=o:b&state=all" --jq .',
    'gh api repos/o/r/pulls',
    'gh api -X GET repos/o/r/pulls -f state=all',
    'gh api repos/o/r/pulls/12 -f state=closed -X PATCH',
    'gh api -X POST repos/o/r/issues/12/assignees -f "assignees[]=me"',
    'gh pr list --head b',
    'gh api "repos/o/r/pulls" --jq . && gh api -X POST repos/o/r/issues/1/comments -f body=x',
  ];
  // The hook answers only when it ran: a command it lets pass gets no answer at all
  const answered = (command) => Object.keys(runHook(repo, command)).some((k) => k !== 'ran');
  for (const command of reads) assert.equal(answered(command), false, command);
  for (const command of makes) assert.equal(answered(command), true, command);
});

// フックは、PRを作る言葉が、引用符やヒアドキュメントの中の文字や、ほかのコマンドの引数にあるだけでは動かない。PRを作るghのコマンドを実行するときは、前に何が付いていても動く（#1317）。
test('the hook runs only when a command runs gh to make a pull request, not when the words are only text', () => {
  const repo = repository();
  const makes = [
    'cd x && gh pr create --title t',
    'GH_TOKEN=abc gh pr create --base main',
    'git push -q origin b 2>&1 | tail -1; gh pr create --assignee me --body-file pr.md 2>&1 | tail -15',
    'gh pr create --title "fix: a; b" --body-file pr.md',
    'git log -1\ngh pr create --fill',
    'TITLE="a b" gh pr create --title "$TITLE"',
    'echo "made $(gh pr create --fill)"',
    "cat > pr.md <<'E'\nbody\nE\ngh pr create --body-file pr.md",
  ];
  const texts = [
    'git commit -m "docs: hand gh pr create to a subagent"',
    "grep -n 'gh pr create' .claude/hooks/verify-before-pr.mjs",
    "cat > body.md <<'E'\nthe hook runs before gh pr create\nE\ngh issue create --body-file body.md",
    'cat > body.md <<E\nor a POST through gh api -X POST repos/o/r/pulls -f title=x\nE',
    'echo "gh api -X POST repos/o/r/pulls -f title=x"',
    'git commit -m \'why the hook stops gh pr create\' && git push',
    'cat <<-E\n\tgh pr create\n\tE',
    'echo \\"gh pr create\\" is a text',
  ];
  const answered = (command) => Object.keys(runHook(repo, command)).some((k) => k !== 'ran');
  for (const command of texts) assert.equal(answered(command), false, command);
  for (const command of makes) assert.equal(answered(command), true, command);
});

// ghの書き方を変えても、PRを作るコマンドの前には動く。大域フラグ、`pr new`、前に付く語（command、env、time、nohup、timeout、sudo、exec、!）、パスや`\`や引用符で書いたgh、`{ }`やif、バッククォート、行の継続、コメントのあとの行、GraphQLのcreatePullRequest、くっついたフィールドである（#1819）。
test('the hook runs before every way of writing gh that makes a pull request', () => {
  const repo = repository();
  const makes = [
    'gh pr create --assignee sosuisen --title "fix: a; b" --body-file /tmp/pr-body.md',
    'gh -R o/r pr create --fill',
    'gh --repo o/r pr create --fill',
    'gh --repo=o/r pr create --fill',
    'gh pr new --fill',
    'gh pr -R o/r create --fill',
    'command gh pr create --fill',
    'env X=1 gh pr create --fill',
    'env -u GH_TOKEN GH_PROMPT_DISABLED=1 gh pr create --fill',
    '/usr/bin/gh pr create --fill',
    'gh.exe pr create --fill',
    '\\gh pr create --fill',
    '"gh" pr create --fill',
    "'gh' 'pr' 'create' --fill",
    'g"h" p\'r\' cre\\ate --fill',
    'time gh pr create --fill',
    'time -p gh pr create --fill',
    'nohup gh pr create --fill',
    'timeout 60 gh pr create --fill',
    'timeout -s KILL 5m gh pr create --fill',
    'sudo -u me gh pr create --fill',
    'exec gh pr create --fill',
    '! gh pr create --fill',
    'nice -n 5 gh pr create --fill',
    '{ gh pr create --fill; }',
    'if true; then gh pr create --fill; fi',
    'f() { gh pr create --fill; }; f',
    'echo `gh pr create --fill`',
    'x=`gh pr create --fill`',
    'x=$(gh pr create --fill)',
    '(gh pr create --fill)',
    'cat <(gh pr create --fill)',
    'true || gh pr create --fill',
    'gh  pr\tcreate --fill',
    'gh pr \\\ncreate --fill',
    'gh \\\n  pr \\\n  create \\\n  --fill',
    "echo hi # it's here\ngh pr create --fill",
    '& "C:\\Program Files\\GitHub CLI\\gh.exe" pr create --fill',
    "gh api graphql -f query='mutation { createPullRequest(input: {}) { clientMutationId } }'",
    'gh api graphql -F query=@create.graphql',
    'gh api repos/o/r/pulls -fhead=feature',
    'gh api repos/o/r/pulls/ -f head=feature',
    'gh api /repos/o/r/pulls -f head=feature',
    'gh api -XPOST repos/o/r/pulls -f head=feature',
    'gh api repos/o/r/pulls --raw-field=head=feature',
    'gh -R o/r api repos/o/r/pulls -f head=feature',
    '`which gh` pr create --fill',
    '$(which gh) pr create --fill',
    'cat <<E\n$(gh pr create --fill)\nE',
    'echo $((1<<2))\ngh pr create --fill',
    'gh pr create --help',
  ];
  for (const command of makes) assert.equal(answeredBy(repo, command), true, command);
});

// ghの外のプログラムに渡したり、変数で呼んだりする形は、中身を見分けきれない。PRを作る言葉があれば、回す側に倒す（#1819）。
test('the hook runs when gh may make a pull request in a form it cannot read through', () => {
  const repo = repository();
  const maybe = [
    'bash -c "gh pr create --fill"',
    "sh -c 'gh pr create --fill'",
    'pwsh -Command "gh pr create --fill"',
    'eval "gh pr create --fill"',
    'c="gh pr create --fill"; $c',
    'c="gh pr create --fill"; bash -c "$c"',
    'echo create | xargs gh pr',
    "bash <<'E'\ngh pr create --fill\nE",
    'find . -exec gh pr create --fill \\;',
    'ssh build-host gh pr create --fill',
    'env -S "gh pr create --fill"',
    'gh\u0000 pr create --fill',
    'cat << 2\ngh pr create --fill',
  ];
  for (const command of maybe) assert.equal(answeredBy(repo, command), true, command);
});

// PRを作る言葉が、書いただけの文字（引用符、ヒアドキュメント、コメント、PRを作らないghのコマンド）にあるだけなら、作業ツリーに変更があっても、フックは何も答えない。コミットのメッセージをヒアドキュメントで渡す形も、止めない（#1819）。
test('the hook does not answer a command that makes no pull request, even on a tree with changes', () => {
  const repo = repository();
  const texts = [
    "git commit -m \"$(cat <<'EOF'\nfix: the hook\n\ngh pr create is read now\nEOF\n)\"",
    "git commit -m \"$(cat <<'EOF'\nfix: the hook\n\nnow `gh pr new` is read\nEOF\n)\"",
    "git commit -m \"$(cat <<'EOF'\nfix: the hook\n\n(a paren, then gh pr create\nEOF\n)\" && git push",
    'git commit -m "$(cat <<EOF\nfix: x\n\ngh pr create in $(echo body)\nEOF\n)"',
    'git commit -m "fix: x\n\nrun gh pr create after $(date)"',
    'git commit -m "docs: hand gh pr create to a subagent"',
    "cat > body.md <<'E'\nthe hook runs before gh pr create\nE\ngh issue create --assignee sosuisen --title t --body-file body.md",
    'gh issue create --title "gh pr create fails" --body x',
    'gh pr view 12',
    'gh pr view 12 # then gh pr create',
    'gh pr list --head b',
    'gh pr list --search "pr create"',
    'gh pr checkout 12',
    'gh pr edit 12 --title "pr create"',
    'gh pr checks 12',
    'gh api repos/o/r/pulls',
    'gh api repos/o/r/pulls/12/comments -f body=x',
    "gh api graphql -f query='query { viewer { login } }'",
    'gh help pr create',
    'gh api --help',
    'echo $(date) pr create',
    'echo "$(git rev-parse HEAD) pr create"',
    "echo $'gh pr create'",
    'cat <<E > notes.md\nrun bash -c "gh pr create" by hand\nE',
    'bash scripts/x.sh # before gh pr create',
    "bash -c 'echo hi' && git log --grep 'gh pr create'",
    'git log --oneline # gh pr create later',
    '# gh pr create\ngit status',
    'git push -u origin HEAD',
    'node scripts/checks.mjs jobs',
  ];
  // The hook would stop a pull request on this tree: a command that it lets pass gets no answer
  write(repo.branch, 'app.txt', 'not committed\n');
  for (const command of texts) assert.equal(answeredBy(repo, command), false, command);
});

// フックは、ほかのリポジトリへPRを作るコマンドでは動かない。向かう先は、-Rや--repo、GH_REPO、gh apiの道で名を挙げたリポジトリか、ghが動くフォルダーのリポジトリである（#1295）。
test('the hook does not run before a command that makes a pull request in another repository', () => {
  const repo = repository();
  const site = join(repo.tmp, 'site');
  git(repo.tmp, 'init', '-q', '--bare', '-b', 'main', join(repo.tmp, 'site.git'));
  clone(join(repo.tmp, 'site.git'), site, 'o/site');
  write(site, 'index.md', 'a page\n');
  commit(site, 'start');
  const notAGitFolder = join(repo.tmp, 'notes');
  mkdirSync(notAGitFolder);

  const others = [
    'gh pr create -R o/site --fill',
    'gh pr create --repo=github.com/o/site --fill',
    'GH_REPO=o/site gh pr create --fill',
    'gh api -X POST repos/o/site/pulls -f title=x',
    `cd "${site}" && gh pr create --fill`,
  ];
  const ours = ['gh pr create -R o/r --fill', 'gh pr create --repo O/R --fill', 'gh api -X POST repos/{owner}/{repo}/pulls -f title=x'];
  const answered = (command, cwd) => Object.keys(runHook(repo, command, cwd)).some((k) => k !== 'ran');
  for (const command of others) assert.equal(answered(command), false, command);
  assert.equal(answered('gh pr create --fill', site), false, 'in the clone of another repository');
  assert.equal(answered('gh pr create --fill', notAGitFolder), false, 'in a folder of no repository');
  for (const command of ours) assert.equal(answered(command), true, command);
  assert.equal(answered(`cd "${site}" && cd "${repo.branch}" && gh pr create --fill`, site), true, 'back in this repository');
});

// A repository whose list of checks picks its job only when a file changed, as the real list does:
// a base read wrong makes the diff empty, and no job runs. The branch is pushed
function baseRepository() {
  const repo = repository();
  write(repo.branch, 'scripts/checks.mjs', stub(['old']).replace('export const jobsFor = () =>', 'export const jobsFor = (files) => files.length === 0 ? [] :'));
  commit(repo.branch, 'pick no job when no file changed');
  git(repo.branch, 'push', '-q', '-u', 'origin', 'feature');
  return repo;
}

// The marks and the list of the runs before, so that the next run of the hook runs the jobs again
function forget(repo) {
  rmSync(repo.ran, { force: true });
  for (const mark of readdirSync(repo.tmp).filter((name) => name.startsWith('old-'))) rmSync(join(repo.tmp, mark));
}

// 土台は、PRを作るコマンドの`--base`と`-B`からだけ読む。ほかのコマンドの`-B`や、本文の中の`--base`は読まない（#1819）。
test('the hook reads the base only from the arguments of the command that makes the pull request', () => {
  const repo = baseRepository();
  const onMain = [
    'git checkout -B feature && gh pr create --fill',
    'gh pr create --title t --body "use --base feature next time"',
    "gh pr create --body-file - <<'E'\nmerge into --base feature\nE",
    'gh pr create --base main --fill',
    'gh pr create -B main --fill',
    'gh pr create --base=main --fill',
    'gh api repos/o/r/pulls -f head=feature -f base=main',
  ];
  for (const command of onMain) {
    forget(repo);
    assert.deepEqual(runHook(repo, command).ran, ['old'], command);
  }
  // The base that the command names: the diff from it is empty, so no job runs
  git(repo.branch, 'push', '-q', 'origin', 'feature:other');
  forget(repo);
  assert.deepEqual(runHook(repo, 'gh pr create --base other --fill').ran, []);
});

// 土台の名が`-`で始まるなど、ブランチの名でなければ、PRを止める。gitに、オプションとして渡さないためである（#1819）。
test('the hook stops a pull request whose base is not the name of a branch', () => {
  const repo = baseRepository();
  for (const command of ['gh pr create --base=--upload-pack=x --fill', 'gh pr create -B "main x" --fill']) {
    const answer = runHook(repo, command);
    assert.equal(answer.permissionDecision, 'deny', command);
    assert.deepEqual(answer.ran, [], command);
  }
});

// `--head`や`-H`で、今のブランチと違うブランチを挙げたら、PRを止める。検証するのは、このチェックアウトのコミットだけだからである（#1819）。
test('the hook stops a pull request of a branch other than the one checked out', () => {
  const repo = baseRepository();
  for (const command of [
    'gh pr create --head other --fill',
    'gh pr create -H other --fill',
    'gh pr create --head=o:other --fill',
    'gh api repos/o/r/pulls -f head=other -f base=main',
  ]) {
    const answer = runHook(repo, command);
    assert.equal(answer.permissionDecision, 'deny', command);
    assert.match(answer.permissionDecisionReason, /other/, command);
    assert.deepEqual(answer.ran, [], command);
  }
  assert.deepEqual(runHook(repo, 'gh pr create --head feature --fill').ran, ['old']);
  forget(repo);
  assert.deepEqual(runHook(repo, 'gh pr create --head o:feature --fill').ran, ['old']);
  // The checkout of main makes a pull request of the branch feature: its commits are not there
  forget(repo);
  const fromMain = runHook(repo, 'gh pr create --head feature --base main --fill', repo.main);
  assert.equal(fromMain.permissionDecision, 'deny');
  assert.deepEqual(fromMain.ran, []);
});

// gh apiでPRを作るとき、headが読めなければ（`--input`のファイル、GraphQL）、PRを止める。検証するブランチが分からないためである（#1819）。
test('the hook stops a pull request through gh api when it cannot read the head', () => {
  const repo = baseRepository();
  for (const command of [
    'gh api repos/o/r/pulls --input body.json',
    "gh api graphql -f query='mutation { createPullRequest(input: {}) { clientMutationId } }'",
  ]) {
    const answer = runHook(repo, command);
    assert.equal(answer.permissionDecision, 'deny', command);
    assert.match(answer.permissionDecisionReason, /head/, command);
    assert.deepEqual(answer.ran, [], command);
  }
});

// フックは、PRを作るコマンドがcdした先のチェックアウトを検証する。セッションの作業フォルダーではない（#1295）。
test('the hook checks the checkout that the command goes to before it makes the pull request', () => {
  const repo = repository();
  write(repo.branch, 'scripts/checks.mjs', stub(['old', 'added']));
  commit(repo.branch, 'add a job');

  const answer = runHook(repo, `cd "${repo.branch}" && gh pr create --fill`, repo.main);
  assert.equal(answer.permissionDecision, undefined);
  assert.deepEqual(answer.ran, ['old', 'added']);
});

// mainが検証のファイルをあとで変えたら、ブランチに取り込むまでPRを止める。
test('the hook stops when main has newer checks', () => {
  const repo = repository();
  write(repo.main, 'scripts/checks.mjs', stub(['old', 'new']));
  commit(repo.main, 'add a job');
  git(repo.main, 'push', '-q', 'origin', 'main');

  const answer = runHook(repo);
  assert.equal(answer.permissionDecision, 'deny');
  assert.match(answer.permissionDecisionReason, /mainを取り込んで/);
  assert.deepEqual(answer.ran, []);

  git(repo.branch, 'pull', '-q', '--no-rebase', '--no-edit', 'origin', 'main');
  assert.deepEqual(runHook(repo).ran, ['old', 'new']);
});

// ブランチが足したジョブは、そのPRの前に回る。
test('the hook runs the jobs that the branch adds', () => {
  const repo = repository();
  write(repo.branch, 'scripts/checks.mjs', stub(['old', 'added']));
  commit(repo.branch, 'add a job');

  const answer = runHook(repo);
  assert.equal(answer.permissionDecision, undefined);
  assert.deepEqual(answer.ran, ['old', 'added']);
});

// ブランチがフックを変えたら、ブランチのフックが回る。
test('the hook of the branch runs when the branch changed it', () => {
  const repo = repository();
  const hook = readFileSync(join(repo.branch, HOOK), 'utf8');
  const marked = hook.replace(
    "const input = JSON.parse(readFileSync(0, 'utf8'));",
    "const input = JSON.parse(readFileSync(0, 'utf8'));\nappendFileSync(process.env.RAN, 'branch hook\\n');",
  );
  assert.notEqual(marked, hook);
  write(repo.branch, HOOK, marked);
  commit(repo.branch, 'change the hook');

  assert.deepEqual(runHook(repo).ran, ['branch hook', 'old']);
});

// mainをpullしていないフックは、PRを止める。
test('the hook stops when its checkout is behind main', () => {
  const repo = repository();
  const other = join(repo.tmp, 'other');
  git(repo.tmp, 'clone', '-q', join(repo.tmp, 'remote.git'), other);
  appendFileSync(join(other, HOOK), '// a newer hook\n');
  commit(other, 'change the hook');
  git(other, 'push', '-q', 'origin', 'main');

  const answer = runHook(repo);
  assert.equal(answer.permissionDecision, 'deny');
  assert.match(answer.permissionDecisionReason, /pull/);
});

// フックは、ほかの機械を使わず、画面に触れる段を飛ばす。飛ばした段はCIに任せ、PRは止めない（ADR 086）。
test('the hook uses no other machine, skips the steps on the screen, and leaves them to the ci', () => {
  const repo = repository();
  write(
    repo.branch,
    'scripts/checks.mjs',
    `export { reportOf } from ${CHECKS};
export const JOBS = { win: { dir: '.' } };
export const jobsFor = () => ['win'];
export const betaLeftOut = () => [];
export const remoteFor = () => ({ platform: 'darwin' });
export const logFileFor = () => process.env.RAN + '.log';
export const runJob = (name, { remote, screen }) => ({
  ran: [{ step: 'build', does: 'build' }],
  skipped: [{ step: 'press keys', does: 'test', why: JSON.stringify({ remote: remote ?? null, screen }) }],
});
`,
  );
  commit(repo.branch, 'a job with a step on the screen');

  const answer = runHook(repo);
  assert.equal(answer.permissionDecision, undefined);
  assert.match(answer.additionalContext, /win: press keys（\{"remote":null,"screen":false\}）/);
  assert.match(answer.additionalContext, /^win: 通りました。2段のうち1段（ビルド1）を回しました。残りの1段（テスト1）は、CIが回します。$/m);
  assert.match(answer.additionalContext, /PRのCIが回し/);
  assert.doesNotMatch(answer.additionalContext, /issue/);
});

// outliner-androidの変更では、フックはcoverage.mjsのテストだけを回す。ほかの段はCIに任せ、段ごとに1行で知らせる。CIは、手元の機械より速く回すためである（開発者が決めた、2026-11-29、#1342）。
test('the hook runs only the test of coverage.mjs for a change of outliner-android, and tells each step that it left to the ci', () => {
  const repo = repository();
  const dir = 'client/apps/native-app/outliner-android';
  // The real list of checks, with the job of outliner-android alone: the other jobs that the
  // change touches would run their own steps here
  const checks = JSON.stringify(pathToFileURL(join(ROOT, 'scripts', 'checks.mjs')).href);
  write(
    repo.branch,
    'scripts/checks.mjs',
    `export * from ${checks};
import { jobsFor as touched } from ${checks};
export const jobsFor = (files) => touched(files).filter((name) => name === 'outliner-android');
`,
  );
  write(repo.branch, `${dir}/coverage.test.mjs`, "import { test } from 'node:test';\ntest('passes', () => {});\n");
  commit(repo.branch, 'change outliner-android');

  const answer = runHook(repo);
  assert.equal(answer.permissionDecision, undefined, answer.permissionDecisionReason);
  // It ran no build and no test: the Kotlin is compiled only in the CI (#1648)
  assert.doesNotMatch(answer.additionalContext, /通りました/);
  assert.deepEqual(
    answer.additionalContext.split('\n').filter((line) => line.startsWith('outliner-android: ')),
    [
      'outliner-android: 通ったことにはなりません。ビルドとテストの段を、この機械では1つも回していません。6段のうち1段（段の道具のテスト1）を回しました。残りの5段（準備1、検査1、テスト2、カバレッジの集計1）は、CIが回します。ほかのモジュールの公開の段4段（準備2、ビルド2）も、CIが回します。',
    ],
  );
  assert.match(answer.additionalContext, /PRのCIが回し/);
  const ci = '（CIが回すので、フックは回さない）';
  assert.deepEqual(
    answer.additionalContext.split('\n').filter((line) => line.startsWith('- ')),
    [
      `- outliner-android: ./generate.sh${ci}`,
      `- outliner-android: ./gradlew ktfmtCheck${ci}`,
      // The publish stage of the bridge that it uses, left to the CI too (#1495)
      `- outliner-android: client-native-bridge-android: rm -rf dist/android${ci}`,
      `- outliner-android: client-native-bridge-android: cargo run -q -p client-native-bridge --features facet_typegen --bin codegen -- kotlin dist/android${ci}`,
      `- outliner-android: client-shell-embedded-android: rm -rf dist/android${ci}`,
      `- outliner-android: client-shell-embedded-android: ./pack-android.sh${ci}`,
      `- outliner-android: node coverage.mjs build${ci}`,
      `- outliner-android: node coverage.mjs device${ci}`,
      `- outliner-android: node coverage.mjs report${ci}`,
    ],
  );
  // The log names each step that ran
  assert.deepEqual(
    readFileSync(logFileFor(repo.branch), 'utf8')
      .split('\n')
      .filter((line) => line.startsWith('$ ')),
    [`$ (${dir}) node --test coverage.test.mjs`],
  );
});

// どの段もCIに任せたジョブは、PRを止めないが、通ったとは言わない。段ごとの知らせのほかに、この機械では1つも回していないことを1行で知らせる（#1343）。
test('the hook does not say that a job passed when it left every step of it to the ci', () => {
  const repo = repository();
  // The real list of checks, with the jobs of the e2e tests and of outliner-android alone
  const checks = JSON.stringify(pathToFileURL(join(ROOT, 'scripts', 'checks.mjs')).href);
  write(
    repo.branch,
    'scripts/checks.mjs',
    `export * from ${checks};
import { jobsFor as touched } from ${checks};
export const jobsFor = () => touched(['rust-toolchain.toml']).filter((name) => ['outliner-react-e2e', 'outliner-android'].includes(name));
`,
  );
  write(repo.branch, 'client/apps/native-app/outliner-android/coverage.test.mjs', "import { test } from 'node:test';\ntest('passes', () => {});\n");
  commit(repo.branch, 'change the core');

  const answer = runHook(repo);
  assert.equal(answer.permissionDecision, undefined, answer.permissionDecisionReason);
  const lines = answer.additionalContext.split('\n');
  assert.doesNotMatch(answer.additionalContext, /通りました/);
  assert.deepEqual(
    lines.filter((line) => line.startsWith('outliner-react-e2e: ')),
    ['outliner-react-e2e: 通ったことにはなりません。ビルドとテストの段を、この機械では1つも回していません。6段のどれも回していません。残りの6段（準備4、テスト1、カバレッジの集計1）は、CIが回します。'],
  );
  const ci = '（CIが回すので、フックは回さない）';
  assert.deepEqual(
    lines.filter((line) => line.startsWith('- outliner-react-e2e: ')),
    ['cargo build --release', 'npm ci', 'npm ci', 'npx playwright install chromium', 'npm run e2e', 'node atlas-coverage.mjs'].map(
      (step) => `- outliner-react-e2e: ${step}${ci}`,
    ),
  );
  // The second time, the marks answer for the jobs, and the hook says the same
  assert.deepEqual(runHook(repo).additionalContext.split('\n'), lines);
});

// 回した段のないジョブだけのときは、通った検証があるとは言わない（#1343）。
test('the hook names no check as passed when it ran no step at all', () => {
  const repo = repository();
  const checks = JSON.stringify(pathToFileURL(join(ROOT, 'scripts', 'checks.mjs')).href);
  write(repo.branch, 'scripts/checks.mjs', `export * from ${checks};\nexport const jobsFor = () => ['outliner-react-e2e'];\n`);
  commit(repo.branch, 'change the e2e tests');

  const answer = runHook(repo);
  assert.equal(answer.permissionDecision, undefined, answer.permissionDecisionReason);
  assert.doesNotMatch(answer.additionalContext, /通りました/);
  assert.match(answer.additionalContext, /^outliner-react-e2e: 通ったことにはなりません。/m);
  assert.match(answer.additionalContext, /PRのCIが回し/);
});

// betaのために外したジョブは、フックが1行で知らせる。黙って外すと、通ったと取られるためである（ADR 092）。
test('the hook tells in one line which jobs it left out as beta', () => {
  const repo = repository();
  write(repo.branch, 'scripts/checks.mjs', stub(['old'], ['slow']));
  commit(repo.branch, 'a beta job');

  const answer = runHook(repo);
  assert.equal(answer.permissionDecision, undefined);
  assert.deepEqual(answer.ran, ['old']);
  const lines = answer.additionalContext.split('\n').filter((line) => line.includes('slow'));
  assert.equal(lines.length, 1);
  assert.match(lines[0], /beta/);
  assert.match(lines[0], /ADR 092/);
  assert.match(lines[0], /node scripts\/checks\.mjs run slow/);
});

// 段をすべて回したジョブは、通ったことを、回した段の数と種類とともに1行で知らせる（#1648）。
test('the hook tells in one line that a job passed, with the steps it ran', () => {
  const repo = repository();

  const answer = runHook(repo);
  assert.equal(answer.permissionDecision, undefined, answer.permissionDecisionReason);
  assert.deepEqual(
    answer.additionalContext.split('\n').filter((line) => line.startsWith('old: ')),
    ['old: 通りました。1段（テスト1）をすべて回しました。'],
  );
});

// betaのために外したジョブがなければ、フックはbetaに触れない。
test('the hook says nothing of beta when no job is left out', () => {
  const repo = repository();

  assert.doesNotMatch(runHook(repo).additionalContext, /beta/);
});

// 検証の途中で例外が出たら、PRを止める。落ちたフックを、Claude Codeは止める答えとして扱わないため。
test('the hook stops the pull request when a check throws', () => {
  const repo = repository();
  write(
    repo.branch,
    'scripts/checks.mjs',
    `export const JOBS = { broken: { dir: '.' } };
export const jobsFor = () => ['broken'];
export const betaLeftOut = () => [];
export const logFileFor = () => process.env.RAN + '.log';
export async function runJob() {
  throw new Error('the check broke');
}
`,
  );
  commit(repo.branch, 'break the checks');

  const answer = runHook(repo);
  assert.equal(answer.permissionDecision, 'deny');
  assert.match(answer.permissionDecisionReason, /the check broke/);
});

// The list of checks of the branch with one job, `stuck`, whose run is `runJob`
const stuckChecks = (runJob) => `export const JOBS = { stuck: { dir: '.' } };
export const jobsFor = () => ['stuck'];
export const betaLeftOut = () => [];
export const logFileFor = () => process.env.RAN + '.log';
export const runJob = ${runJob};
`;

// フックが答えを出さずに終わっても、PRは通らない。どの道で終わっても、終了コードは0（答えを出した）か2（止める）である。Claude Codeは、そのほかの終了コードを、止めない失敗として扱うため（#1819）。
test('the hook ends with an answer or with exit code 2 when its input is not json, or when a check never settles', () => {
  const repo = repository();
  const broken = runHookProcess(repo, undefined, undefined, { input: 'not json' });
  assert.equal(broken.status, 2, broken.stdout);

  // A promise that never settles ends the process with nothing left to run
  write(repo.branch, 'scripts/checks.mjs', stuckChecks('() => new Promise(() => {})'));
  commit(repo.branch, 'a check that never settles');
  const stuck = runHookProcess(repo, 'gh pr create');
  assert.equal(stuck.status, 2, stuck.stdout);
  assert.match(stuck.stderr, /PR/);
});

// コマンドを読む部分が例外を出したときは、コマンドに語としての`gh`があるときだけ止め、なければ何も答えずに通す。読み方の不具合で、PRと関係のないコマンドまで止めないためである。PRを作るには`gh`が要る。入力がJSONとして読めなければ、生の入力の文字で見る（開発者が決めた、2026-12-08、#1819）。
test('the hook stops a command that it cannot read only when the command has the word gh', () => {
  const repo = repository();
  const ends = (input) => runHookProcess(repo, undefined, undefined, { input });
  // A command that is not a string makes the reader throw, as an input that is not JSON does
  const notAString = (command) => JSON.stringify({ tool_input: { command }, cwd: repo.branch });
  const passes = ['not json', '{"tool_input": {"command": "git status"', notAString(['git', 'status'])];
  const stops = ['{"tool_input": {"command": "gh pr create"', '{"tool_input": {"command": "/usr/bin/gh pr create"', notAString(['gh', 'pr', 'create'])];
  // `gh` inside another word is not the program
  const notTheWord = ['{"tool_input": {"command": "ghost --high"', notAString(['ghost', '--high', 'sigh-gh-x'])];
  for (const input of [...passes, ...notTheWord]) {
    const r = ends(input);
    assert.equal(r.status, 0, `${input}: ${r.stderr}`);
    assert.equal(r.stdout.trim(), '', input);
  }
  for (const input of stops) {
    const r = ends(input);
    const denied = r.status === 0 && JSON.parse(r.stdout || '{}').hookSpecificOutput?.permissionDecision === 'deny';
    assert.ok(r.status === 2 || denied, `${input}: status ${r.status}`);
  }
});

// 回り続けるジョブは、フックの持ち時間で止め、PRを止める。持ち時間は、設定の時間切れより短い。設定の`onFailure`を読まない古いClaude Codeでも、時間切れでPRが通らないため（#1819）。
test('the hook stops the pull request when a check runs past its deadline', () => {
  const repo = repository();
  write(repo.branch, 'scripts/checks.mjs', stuckChecks('() => new Promise(() => setInterval(() => {}, 1000))'));
  commit(repo.branch, 'a check that runs on');

  const started = Date.now();
  const answer = runHook(repo, 'gh pr create', repo.branch, { env: { PETA_VERIFY_DEADLINE: '1' } });
  assert.equal(answer.permissionDecision, 'deny');
  assert.match(answer.permissionDecisionReason, /持ち時間/);
  // A deadline of one second, and a few seconds of git around it
  assert.ok(Date.now() - started < 15000, `${Date.now() - started} ms`);
});

// 形の違う結果は、通ったことにしない。印も残さないので、次に同じコミットで回し直せる。
test('the hook stops and leaves no mark when a check answers in another shape', () => {
  const repo = repository();
  write(
    repo.branch,
    'scripts/checks.mjs',
    `export const JOBS = { odd: { dir: '.' } };
export const jobsFor = () => ['odd'];
export const betaLeftOut = () => [];
export const logFileFor = () => process.env.RAN + '.log';
export const runJob = () => ({ remote: [] });
`,
  );
  commit(repo.branch, 'answer in another shape');

  const answer = runHook(repo);
  assert.equal(answer.permissionDecision, 'deny');
  const head = git(repo.branch, 'rev-parse', 'HEAD');
  assert.equal(existsSync(join(repo.tmp, `odd-${head}`)), false);
});

// 動いているフックがmainと違えば、起動したあとにディスクのファイルがmainと同じになっても、PRを止める。
test('the hook stops when it started from a file older than main, even if the file is pulled while it runs', () => {
  const repo = repository();
  const onMain = readFileSync(join(repo.main, HOOK), 'utf8');
  // The running hook is older than main, and a pull puts the hook of main on disk right after it starts
  // A function gives the text as it is: in a string, `$` and the mark after it would be read as a
  // pattern of the replacement, and the hook has such marks in its comments
  const older = onMain.replace(
    "const input = JSON.parse(readFileSync(0, 'utf8'));",
    () =>
      `const input = JSON.parse(readFileSync(0, 'utf8'));\nwriteFileSync(fileURLToPath(import.meta.url), ${JSON.stringify(onMain)});`,
  );
  assert.notEqual(older, onMain);
  write(repo.main, HOOK, older);

  const answer = runHook(repo);
  assert.equal(answer.permissionDecision, 'deny');
  assert.match(answer.permissionDecisionReason, /pull/);
  assert.deepEqual(answer.ran, []);
});

const PLANS = 'docs/plans.md';
const GEAR = '2026-11-29 ギア5速：テストもコードもAIが書く\n2026-10-30 ギア3速：ステップごとにレビューする\n';
const RESET = 'docs: put docs/plans.md back to the gear lines before the pull request';

// A repository where main has the gear lines alone in docs/plans.md, and the branch has `plans`
// there, pushed to its upstream
function plansRepository(plans) {
  const repo = repository();
  write(repo.main, PLANS, GEAR);
  commit(repo.main, 'the gear lines');
  git(repo.main, 'push', '-q', 'origin', 'main');
  git(repo.branch, 'pull', '-q', '--no-rebase', '--no-edit', 'origin', 'main');
  write(repo.branch, PLANS, plans);
  commit(repo.branch, 'a test list');
  git(repo.branch, 'push', '-q', '-u', 'origin', 'feature');
  return { ...repo, remote: join(repo.tmp, 'remote.git') };
}

// docs/plans.mdにギアの行のほかの行があれば、フックはギアの行だけに戻してコミットし、上流へpushしてから、PRを通す。マージしたブランチのテストリストがmainに残り、並ぶブランチの間でぶつかるためである（開発者が決めた、2026-11-29、#1361）。
test('the hook puts docs/plans.md back to the gear lines, commits it and pushes it before the pull request', () => {
  const repo = plansRepository(`${GEAR}\n## #1 a task\n\n- [x] a test\n`);

  const answer = runHook(repo);
  assert.equal(answer.permissionDecision, undefined, answer.permissionDecisionReason);
  assert.equal(readFileSync(join(repo.branch, PLANS), 'utf8'), GEAR);
  assert.equal(git(repo.branch, 'log', '-1', '--format=%B'), RESET);
  assert.equal(git(repo.branch, 'status', '--porcelain'), '');
  assert.equal(git(repo.remote, 'rev-parse', 'feature'), git(repo.branch, 'rev-parse', 'HEAD'));
  assert.doesNotMatch(git(repo.branch, 'diff', '--name-only', 'origin/main...HEAD'), /plans/);
  assert.match(answer.additionalContext, /docs\/plans\.mdを、ギアの行だけに戻し/);
});

// 検証は、戻したコミットに対して回る。ジョブを選ぶファイルに、docs/plans.mdは入らない。
test('the hook checks the commit that put docs/plans.md back, and picks the jobs without it', () => {
  const repo = plansRepository(`${GEAR}\n- [ ] a test\n`);
  write(
    repo.branch,
    'scripts/checks.mjs',
    stub(['old']).replace('export const jobsFor = () =>', "export const jobsFor = (files) => appendFileSync(process.env.RAN, files.join(' ') + '\\n') ??"),
  );
  commit(repo.branch, 'tell the files');
  git(repo.branch, 'push', '-q');

  const answer = runHook(repo);
  assert.equal(answer.permissionDecision, undefined, answer.permissionDecisionReason);
  assert.deepEqual(answer.ran, ['app.txt scripts/checks.mjs', 'old']);
  const head = git(repo.branch, 'rev-parse', 'HEAD');
  assert.equal(git(repo.branch, 'log', '-1', '--format=%s'), RESET);
  assert.equal(existsSync(join(repo.tmp, `old-${head}`)), true);
});

// docs/plans.mdがギアの行だけのときは、フックは何もコミットせず、何も知らせない。
test('the hook commits nothing when docs/plans.md has the gear lines alone', () => {
  const repo = plansRepository(`2026-11-30 ギア4速：まとめてレビューする\n${GEAR}`);
  const before = git(repo.branch, 'rev-parse', 'HEAD');

  const answer = runHook(repo);
  assert.equal(answer.permissionDecision, undefined, answer.permissionDecisionReason);
  assert.equal(git(repo.branch, 'rev-parse', 'HEAD'), before);
  assert.doesNotMatch(answer.additionalContext, /plans/);
});

// docs/plans.mdの先頭にギアの行がなければ、フックはファイルを変えず、PRも止めない。戻す先が分からないことを知らせる。
test('the hook leaves docs/plans.md as it is when it starts with no gear line, and tells why', () => {
  const plans = '# plans\n\n- [ ] a test\n';
  const repo = plansRepository(plans);
  const before = git(repo.branch, 'rev-parse', 'HEAD');

  const answer = runHook(repo);
  assert.equal(answer.permissionDecision, undefined, answer.permissionDecisionReason);
  assert.equal(readFileSync(join(repo.branch, PLANS), 'utf8'), plans);
  assert.equal(git(repo.branch, 'rev-parse', 'HEAD'), before);
  assert.match(answer.additionalContext, /docs\/plans\.mdの先頭にギアの行がない/);
});

// 上流のないブランチでは、戻したコミットをpushできないので、フックはコミットせずにPRを止め、pushしてから作り直すよう告げる。
test('the hook stops the pull request without a commit when the branch has no upstream', () => {
  const repo = plansRepository(`${GEAR}\n- [ ] a test\n`);
  git(repo.branch, 'branch', '-q', '--unset-upstream');
  const before = git(repo.branch, 'rev-parse', 'HEAD');

  const answer = runHook(repo);
  assert.equal(answer.permissionDecision, 'deny');
  assert.match(answer.permissionDecisionReason, /上流がありません/);
  assert.equal(git(repo.branch, 'rev-parse', 'HEAD'), before);
  assert.equal(git(repo.branch, 'status', '--porcelain'), '');
  assert.deepEqual(answer.ran, []);
});

// pushに失敗したら、フックは戻したコミットを取り消してPRを止める。コミットが手元に残ると、次の回はギアの行だけに見えて、pushしないままPRを作らせるためである。
test('the hook takes back its commit and stops the pull request when the push fails', () => {
  const repo = plansRepository(`${GEAR}\n- [ ] a test\n`);
  // Another checkout pushes to the branch first, so the push of the hook is not a fast-forward
  const other = join(repo.tmp, 'other');
  git(repo.tmp, 'clone', '-q', '-b', 'feature', repo.remote, other);
  write(other, 'other.txt', 'other\n');
  commit(other, 'another change');
  git(other, 'push', '-q', 'origin', 'feature');
  const before = git(repo.branch, 'rev-parse', 'HEAD');

  const answer = runHook(repo);
  assert.equal(answer.permissionDecision, 'deny');
  assert.match(answer.permissionDecisionReason, /pushに失敗しました/);
  assert.equal(git(repo.branch, 'rev-parse', 'HEAD'), before);
  assert.equal(git(repo.branch, 'status', '--porcelain'), '');
  assert.deepEqual(answer.ran, []);
});

// mainの検証のファイルが新しいときは、フックはdocs/plans.mdを戻さずにPRを止める。mainを取り込んだあとの新しい検証が、戻すかどうかを決めるためである。
test('the hook does not put docs/plans.md back when main has newer checks', () => {
  const repo = plansRepository(`${GEAR}\n- [ ] a test\n`);
  write(repo.main, 'scripts/checks.mjs', stub(['old', 'new']));
  commit(repo.main, 'add a job');
  git(repo.main, 'push', '-q', 'origin', 'main');
  const before = git(repo.branch, 'rev-parse', 'HEAD');

  const answer = runHook(repo);
  assert.equal(answer.permissionDecision, 'deny');
  assert.match(answer.permissionDecisionReason, /mainを取り込んで/);
  assert.equal(git(repo.branch, 'rev-parse', 'HEAD'), before);
  assert.equal(git(repo.remote, 'rev-parse', 'feature'), before);
});

// 戻したあとに回すジョブがなくても、フックはdocs/plans.mdを戻してpushしたことを知らせる。docs/plans.mdだけを変えたブランチが、そうなる。
test('the hook tells that it put docs/plans.md back even when no job is left to run', () => {
  const repo = plansRepository(`${GEAR}\n- [ ] a test\n`);
  write(repo.branch, 'scripts/checks.mjs', stub([]));
  commit(repo.branch, 'no job');
  git(repo.branch, 'push', '-q');

  const answer = runHook(repo);
  assert.equal(answer.permissionDecision, undefined, answer.permissionDecisionReason);
  assert.equal(git(repo.remote, 'rev-parse', 'feature'), git(repo.branch, 'rev-parse', 'HEAD'));
  assert.match(answer.additionalContext ?? '', /docs\/plans\.mdを、ギアの行だけに戻し/);
});

// 改行がCRLFのdocs/plans.mdでも、フックはギアの行を、その改行のまま残す。Windowsの作業ツリーは、CRLFで書かれることがあるためである。
test('the hook keeps the gear lines with their line ends when docs/plans.md ends its lines with CRLF', () => {
  const gear = GEAR.replace(/\n/g, '\r\n');
  const repo = plansRepository(`${gear}\r\n- [ ] a test\r\n`);

  const answer = runHook(repo);
  assert.equal(answer.permissionDecision, undefined, answer.permissionDecisionReason);
  assert.equal(readFileSync(join(repo.branch, PLANS), 'utf8'), gear);
  assert.equal(git(repo.branch, 'log', '-1', '--format=%s'), RESET);
});
