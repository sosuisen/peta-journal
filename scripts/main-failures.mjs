// Opens an issue for each job that failed in a run of the CI on a push to main (ADR 100 (3)). The
// run on main does not stop anything: the merged pull request stays, and the next one is not
// stopped. The developer decides when to take up the issue.
//
// One issue for each job: its title names the job. When an open issue has that title already, no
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
// Usage: NEEDS='{"rust":{"result":"failure"}}' RERUNS=<folder> RUN_URL=<url> SHA=<commit> node scripts/main-failures.mjs

import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const ASSIGNEE = 'sosuisen';

// The jobs that failed or were cancelled, in the order of `needs`
export function failedJobs(needs) {
  return Object.entries(needs)
    .filter(([, job]) => ['failure', 'cancelled'].includes(job?.result))
    .map(([name]) => name);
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

// Opens an issue for each { title, body } that has no open issue of that title. `gh` runs the
// GitHub CLI with the arguments, and returns its output
function openTitled(issues, gh) {
  const open = new Set(
    JSON.parse(gh(['issue', 'list', '--state', 'open', '--search', 'CI on main in:title', '--limit', '200', '--json', 'title'])).map(
      (issue) => issue.title,
    ),
  );
  for (const { title, body } of issues) {
    if (open.has(title)) continue;
    gh(['issue', 'create', '--title', title, '--body', body, '--assignee', ASSIGNEE]);
  }
}

// Opens the issues of the failed jobs that have no open issue
export function openIssues(jobs, { gh, runUrl, sha }) {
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
  openTitled(issues, gh);
}

// Opens the issues of the tests that passed only on a rerun, and have no open issue
export function openRerunIssues(tests, { gh, runUrl, sha }) {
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
  openTitled(issues, gh);
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const jobs = failedJobs(JSON.parse(process.env.NEEDS ?? '{}'));
  console.log(jobs.length > 0 ? `failed on main: ${jobs.join(', ')}` : 'no job failed on main');
  const gh = (args) => execFileSync('gh', args, { encoding: 'utf8' });
  openIssues(jobs, { gh, runUrl: process.env.RUN_URL, sha: process.env.SHA });
  const reruns = process.env.RERUNS ? rerunTests(process.env.RERUNS) : [];
  console.log(reruns.length > 0 ? `passed only on a rerun on main: ${reruns.map((r) => `${r.module} ${r.test}`).join(', ')}` : 'no test passed only on a rerun');
  openRerunIssues(reruns, { gh, runUrl: process.env.RUN_URL, sha: process.env.SHA });
}
