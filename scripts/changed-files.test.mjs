// Tests of the files that the plan job of the CI counts (`changedFiles` of scripts/checks.mjs).
// Each test builds a small repository with main and the branch of a pull request, and the merge
// commit that GitHub checks out for a pull request (refs/pull/N/merge): its first parent is main
// as it is now, and its second the head of the pull request.
//
// A pull request counts only the files that it changed itself, also after main went on (#1739,
// ADR 100). When the commit is not such a merge, every file counts: the safe side runs more jobs.

import assert from 'node:assert/strict';
import { execFileSync, spawnSync } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { test } from 'node:test';
import { ROOT, changedFiles } from './checks.mjs';
import { tempFolder } from './temp-folder.mjs';

function git(cwd, ...args) {
  return execFileSync('git', ['-c', 'user.name=test', '-c', 'user.email=test@example.com', ...args], {
    cwd,
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'ignore'],
  }).trim();
}

function commit(dir, path, text) {
  mkdirSync(dirname(join(dir, path)), { recursive: true });
  writeFileSync(join(dir, path), text);
  git(dir, 'add', '-A');
  git(dir, 'commit', '-q', '-m', `change ${path}`);
}

// A repository whose main has one file, and a branch `feature` from it that changed docs/pr.md.
// Returns the folder and the head of the branch
function pullRequest() {
  const dir = tempFolder('peta-changed-files-');
  git(dir, 'init', '-q', '-b', 'main');
  commit(dir, 'start.txt', 'one\n');
  git(dir, 'checkout', '-q', '-b', 'feature');
  commit(dir, 'docs/pr.md', 'the pull request\n');
  const head = git(dir, 'rev-parse', 'HEAD');
  git(dir, 'checkout', '-q', 'main');
  return { dir, head };
}

// Checks out what GitHub checks out for the pull request: main as it is now, with the branch merged
function checkOutMerge(dir) {
  git(dir, 'checkout', '-q', '--detach', 'main');
  git(dir, 'merge', '-q', '--no-ff', '-m', 'merge the pull request', 'feature');
}

// mainが、PRを作ったあとに進んでいても、PRが数えるのは、PR自身が変えたファイルだけである。
test('a pull request counts only its own files, after main went on since it was opened', () => {
  const { dir, head } = pullRequest();
  commit(dir, 'client/libs/client-core/src/lib.rs', 'main went on\n');
  checkOutMerge(dir);
  assert.deepEqual(changedFiles('pull_request', head, dir), ['docs/pr.md']);
});

// mainが進んでいないPRも、数えるのは、PR自身が変えたファイルである。
test('a pull request up to date with main counts its own files', () => {
  const { dir, head } = pullRequest();
  checkOutMerge(dir);
  assert.deepEqual(changedFiles('pull_request', head, dir), ['docs/pr.md']);
});

// PRが途中でmainを取り込み、そのあとmainがまた進んでも、数えるのは、PR自身が変えたファイルだけである。
test('a pull request that took in main once counts only its own files, after main went on again', () => {
  const { dir, head: first } = pullRequest();
  commit(dir, 'journal/one.rs', 'main went on\n');
  git(dir, 'checkout', '-q', 'feature');
  git(dir, 'merge', '-q', '--no-ff', '-m', 'take in main', 'main');
  commit(dir, 'docs/more.md', 'more of the pull request\n');
  const head = git(dir, 'rev-parse', 'HEAD');
  assert.notEqual(head, first);
  git(dir, 'checkout', '-q', 'main');
  commit(dir, 'atlas/two.rs', 'main went on again\n');
  checkOutMerge(dir);
  assert.deepEqual(changedFiles('pull_request', head, dir), ['docs/more.md', 'docs/pr.md']);
});

// PRと同じ変更が、別のコミットでmainにも入ったファイルも、PRのファイルとして数える。PRが変えたファイルだからである。
test('a pull request counts a file it changed, also when main got the same change in another commit', () => {
  const { dir } = pullRequest();
  git(dir, 'checkout', '-q', 'feature');
  commit(dir, 'client/x.rs', 'the same change\n');
  const head = git(dir, 'rev-parse', 'HEAD');
  git(dir, 'checkout', '-q', 'main');
  commit(dir, 'client/x.rs', 'the same change\n');
  checkOutMerge(dir);
  assert.deepEqual(changedFiles('pull_request', head, dir), ['client/x.rs', 'docs/pr.md']);
});

// 基点が2つある履歴（criss-cross）でも、マージの結果がmainと違うファイルは、すべて数える。
// PRがmainを取り込んだあと、mainがPRの古いコミットをマージし、そのあとPRが、mainの変えたファイルを元に戻した場面である。
test('a pull request with two merge bases counts every file where the merge differs from main', () => {
  const { dir } = pullRequest();
  const f1 = git(dir, 'rev-parse', 'feature');
  commit(dir, 'client/x.rs', 'main changed it\n');
  git(dir, 'checkout', '-q', 'feature');
  git(dir, 'merge', '-q', '--no-ff', '-m', 'take in main', 'main');
  git(dir, 'checkout', '-q', 'main');
  git(dir, 'merge', '-q', '--no-ff', '-m', 'merge the old commit of the branch', f1);
  git(dir, 'checkout', '-q', 'feature');
  git(dir, 'rm', '-q', 'client/x.rs');
  git(dir, 'commit', '-q', '-m', 'take back the change of main');
  commit(dir, 'docs/f3.md', 'more of the pull request\n');
  const head = git(dir, 'rev-parse', 'HEAD');
  git(dir, 'checkout', '-q', 'main');
  checkOutMerge(dir);
  assert.deepEqual(git(dir, 'merge-base', '--all', 'HEAD^1', 'HEAD^2').split('\n').length, 2);
  assert.ok(changedFiles('pull_request', head, dir).includes('client/x.rs'));
  assert.ok(changedFiles('pull_request', head, dir).includes('docs/f3.md'));
});

// マージの基点が分からない（浅いclone、無関係の履歴）ときは、例外を投げる。CIのplanの段が落ち、ジョブを少なく選ぶことはない。
test('a pull request whose merge has no merge base throws, so that the plan fails and never picks fewer jobs', () => {
  const dir = tempFolder('peta-changed-files-');
  git(dir, 'init', '-q', '-b', 'main');
  commit(dir, 'start.txt', 'one\n');
  git(dir, 'checkout', '-q', '--orphan', 'feature');
  git(dir, 'rm', '-q', '-r', '--cached', '.');
  commit(dir, 'docs/pr.md', 'the pull request\n');
  const head = git(dir, 'rev-parse', 'HEAD');
  git(dir, 'checkout', '-q', '-f', '--detach', 'main');
  git(dir, 'merge', '-q', '--no-ff', '--allow-unrelated-histories', '-m', 'merge the pull request', 'feature');
  assert.throws(() => changedFiles('pull_request', head, dir));
});

// チェックアウトしたコミットがマージのコミットでないPRでは、すべてのファイルを数える。安全な側に倒し、ジョブを多く回す。
test('a pull request whose commit is not a merge counts every file', () => {
  const { dir, head } = pullRequest();
  git(dir, 'checkout', '-q', 'feature');
  assert.deepEqual(changedFiles('pull_request', head, dir), ['docs/pr.md', 'start.txt']);
});

// マージのコミットの2つ目の親が、PRの先と違うときは、すべてのファイルを数える。何のマージか分からないためである。
test('a pull request whose merge is not of its head counts every file', () => {
  const { dir } = pullRequest();
  commit(dir, 'client/libs/client-core/src/lib.rs', 'main went on\n');
  checkOutMerge(dir);
  assert.deepEqual(changedFiles('pull_request', 'not-the-head', dir), [
    'client/libs/client-core/src/lib.rs',
    'docs/pr.md',
    'start.txt',
  ]);
});

// PRの先が分からないときは、すべてのファイルを数える。
test('a pull request with no head given counts every file', () => {
  const { dir } = pullRequest();
  checkOutMerge(dir);
  assert.deepEqual(changedFiles('pull_request', '', dir), ['docs/pr.md', 'start.txt']);
});

// mainへのプッシュでは、マージのコミットでも、すべてのファイルを数える（ADR 100の(3)）。
test('a push to main counts every file, also for a merge commit', () => {
  const { dir, head } = pullRequest();
  checkOutMerge(dir);
  assert.deepEqual(changedFiles('push', head, dir), ['docs/pr.md', 'start.txt']);
});

// 手で起こした回では、すべてのファイルを数える。
test('a run by hand counts every file', () => {
  const { dir } = pullRequest();
  git(dir, 'checkout', '-q', 'feature');
  assert.deepEqual(changedFiles('workflow_dispatch', '', dir), ['docs/pr.md', 'start.txt']);
});

// コマンド`changed`は、changedFilesのファイルを1行に1つずつ出す。CIのplanは、この出力からジョブを選ぶ。
test('the changed command prints the files of changedFiles, one on each line', () => {
  const changed = (...args) => spawnSync(process.execPath, [join(ROOT, 'scripts', 'checks.mjs'), 'changed', ...args], { encoding: 'utf8' });
  const lines = (r) => r.stdout.split('\n').filter(Boolean);
  const push = changed('push', '');
  assert.equal(push.status, 0);
  assert.ok(push.stdout.endsWith('\n'));
  assert.deepEqual(lines(push), execFileSync('git', ['ls-files'], { cwd: ROOT, encoding: 'utf8' }).split('\n').filter(Boolean));
  // The guard job checks out the merge of the pull request, whose second parent is its head
  const parents = git(ROOT, 'rev-list', '--parents', '-n', '1', 'HEAD').split(' ');
  const head = parents[2] ?? parents[0];
  assert.deepEqual(lines(changed('pull_request', head)), changedFiles('pull_request', head));
});
