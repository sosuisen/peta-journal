// Opens an issue for each job that failed in a run of the CI on a push to main (ADR 100 (3)). A job
// that was cancelled or skipped did not fail, and gets none (#1634). The run on main does not stop
// anything: the merged pull request stays, and the next one is not stopped. The developer decides
// when to take up the issue.
//
// One issue for each job: its title names the job of scripts/checks.mjs that failed. The matrix
// job `rust` holds several of them, and `needs` carries only its id, so the names come from the
// jobs of the run (the API of GitHub, RUN_ID): a job of `rust` shows its workspace. The shards of a
// module make one issue under the name of the module, so that a flaky screen does not open one for
// each shard (#1518). A new issue goes to the Backlog.
// When an open issue has that title already, no
// other is opened, however many runs fail the job until it is closed. The issue is assigned to the
// developer. The `issues` job of .github/workflows/ci.yml runs it, after the other jobs, with
// NEEDS set to the JSON of their results (`toJSON(needs)`) and GH_TOKEN to a token that may write
// issues.
//
// It also opens an issue for each test that failed in a shard and passed when the shard ran it once
// more: the developer allowed that rerun on the condition that no flaky test is hidden (2026-12-03,
// #1524). The shard jobs hand the names in small artifacts, `reruns-<module>-<shard>`, each with a
// reruns.txt of one test a line. The `issues` job downloads them into the folder RERUNS.
//
// Usage: NEEDS='{"rust":{"result":"failure"}}' RUN_ID=<id> RERUNS=<folder> RUN_URL=<url> SHA=<commit> node scripts/main-failures.mjs

import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const ASSIGNEE = 'sosuisen';

// A job that was cancelled did not fail, and neither did one that did not run (`skipped`): a run of
// main cancelled by hand opened four issues for jobs that had not failed (#1634)
const FAILED = 'failure';

// The module of each job of shards in ci.yml
const SHARDS = { 'outliner-ios-shard': 'outliner-ios', 'outliner-android-device': 'outliner-android' };

// The jobs of scripts/checks.mjs that failed, in the order of `needs`, each once. `run` is the jobs
// of the run, { name, conclusion }: the failed ones of the matrix `rust` stand for it, also when the
// matrix was cancelled after one of them failed. Without them, a failed `rust` stays
export function failedJobs(needs, run = []) {
  const workspaces = JSON.parse(needs.plan?.outputs?.rust ?? '[]');
  const names = Object.entries(needs).flatMap(([id, job]) => {
    const failed = job?.result === FAILED;
    if (id !== 'rust') return failed ? [SHARDS[id] ?? id] : [];
    if (!failed && job?.result !== 'cancelled') return [];
    const failedInRun = run.filter((ran) => workspaces.includes(ran.name) && ran.conclusion === FAILED).map((ran) => ran.name);
    return failedInRun.length > 0 || !failed ? failedInRun : [id];
  });
  return [...new Set(names)];
}

// The jobs of the run `id`, { name, conclusion }, or none when the API does not give them
export function runJobs(id, { gh, warn = console.warn }) {
  try {
    return gh(['api', '--paginate', `repos/{owner}/{repo}/actions/runs/${id}/jobs`, '--jq', '.jobs[] | {name, conclusion}'])
      .split('\n')
      .filter(Boolean)
      .map((line) => JSON.parse(line));
  } catch (error) {
    warn(`::warning::the jobs of the run were not read, so the matrix keeps the id of ci.yml: ${error.message}`);
    return [];
  }
}

export const issueTitle = (job) => `CI on main: the job ${job} failed`;

export const rerunTitle = (module, test) => `CI on main: the test ${test} of ${module} passed only on a rerun`;

// The tests that passed only on a rerun, from the folders of the artifacts in `dir`, sorted. A
// folder is named reruns-<module>-<shard>
export function rerunTests(dir) {
  if (!existsSync(dir)) return [];
  const tests = [];
  for (const folder of readdirSync(dir)) {
    const module = folder.match(/^reruns-(.+)-\d+$/)?.[1];
    const file = join(dir, folder, 'reruns.txt');
    if (!module || !existsSync(file)) continue;
    for (const test of readFileSync(file, 'utf8').split('\n').map((l) => l.trim()).filter(Boolean)) tests.push({ module, test });
  }
  return tests.sort((a, b) => `${a.module} ${a.test}`.localeCompare(`${b.module} ${b.test}`));
}

// Opens an issue for each { title, body } that has no open issue of that title, and then moves it to
// the Backlog. When the move fails, the issue stays and a warning tells it. `gh` runs the GitHub CLI
// with the arguments, and returns its output
function openTitled(issues, gh, warn = console.warn) {
  const open = new Set(
    JSON.parse(gh(['issue', 'list', '--state', 'open', '--search', 'CI on main in:title', '--limit', '200', '--json', 'title'])).map(
      (issue) => issue.title,
    ),
  );
  for (const { title, body } of issues) {
    if (open.has(title)) continue;
    const url = gh(['issue', 'create', '--title', title, '--body', body, '--assignee', ASSIGNEE]).trim();
    try {
      const number = url.match(/\/issues\/(\d+)$/)?.[1];
      if (!number) throw new Error(`no number of the issue in "${url}"`);
      gh(['api', '-X', 'PATCH', `repos/{owner}/{repo}/issues/${number}`, '-f', 'status=Backlog']);
    } catch (error) {
      warn(`::warning::${url} was not moved to the Backlog: ${error.message}`);
    }
  }
}

// Opens the issues of the failed jobs that have no open issue
export function openIssues(jobs, { gh, runUrl, sha, warn }) {
  const issues = jobs.map((job) => ({
    title: issueTitle(job),
    body: [
      `The job \`${job}\` failed in the CI on main, at ${sha}.`,
      '',
      `Run: ${runUrl}`,
      '',
      'Opened by scripts/main-failures.mjs (ADR 100). No other issue is opened for this job while this one is open.',
    ].join('\n'),
  }));
  openTitled(issues, gh, warn);
}

// Opens the issues of the tests that passed only on a rerun, and have no open issue
export function openRerunIssues(tests, { gh, runUrl, sha, warn }) {
  const issues = tests.map(({ module, test }) => ({
    title: rerunTitle(module, test),
    body: [
      `The test \`${test}\` of ${module} failed in its shard in the CI on main, at ${sha}, and passed when the shard ran it once more. It is flaky.`,
      '',
      `Run: ${runUrl}`,
      '',
      'Opened by scripts/main-failures.mjs (#1524). No other issue is opened for this test while this one is open.',
    ].join('\n'),
  }));
  openTitled(issues, gh, warn);
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const gh = (args) => execFileSync('gh', args, { encoding: 'utf8' });
  const jobs = failedJobs(JSON.parse(process.env.NEEDS ?? '{}'), process.env.RUN_ID ? runJobs(process.env.RUN_ID, { gh }) : []);
  console.log(jobs.length > 0 ? `failed on main: ${jobs.join(', ')}` : 'no job failed on main');
  openIssues(jobs, { gh, runUrl: process.env.RUN_URL, sha: process.env.SHA });
  const reruns = process.env.RERUNS ? rerunTests(process.env.RERUNS) : [];
  console.log(reruns.length > 0 ? `passed only on a rerun on main: ${reruns.map((r) => `${r.module} ${r.test}`).join(', ')}` : 'no test passed only on a rerun');
  openRerunIssues(reruns, { gh, runUrl: process.env.RUN_URL, sha: process.env.SHA });
}
