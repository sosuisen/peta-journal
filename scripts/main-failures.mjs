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
// Usage: NEEDS='{"rust":{"result":"failure"}}' RUN_URL=<url> SHA=<commit> node scripts/main-failures.mjs

import { execFileSync } from 'node:child_process';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const ASSIGNEE = 'sosuisen';

// The jobs that failed or were cancelled, in the order of `needs`
export function failedJobs(needs) {
  return Object.entries(needs)
    .filter(([, job]) => ['failure', 'cancelled'].includes(job?.result))
    .map(([name]) => name);
}

export const issueTitle = (job) => `CI on main: the job ${job} failed`;

// Opens the issues of the failed jobs that have no open issue. `gh` runs the GitHub CLI with the
// arguments, and returns its output
export function openIssues(jobs, { gh, runUrl, sha }) {
  const open = new Set(
    JSON.parse(gh(['issue', 'list', '--state', 'open', '--search', 'CI on main in:title', '--limit', '200', '--json', 'title'])).map(
      (issue) => issue.title,
    ),
  );
  for (const job of jobs) {
    const title = issueTitle(job);
    if (open.has(title)) continue;
    const body = [
      `The job \`${job}\` failed in the CI on main, at ${sha}.`,
      '',
      `Run: ${runUrl}`,
      '',
      'Opened by scripts/main-failures.mjs (ADR 100). No other issue is opened for this job while this one is open.',
    ].join('\n');
    gh(['issue', 'create', '--title', title, '--body', body, '--assignee', ASSIGNEE]);
  }
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const jobs = failedJobs(JSON.parse(process.env.NEEDS ?? '{}'));
  console.log(jobs.length > 0 ? `failed on main: ${jobs.join(', ')}` : 'no job failed on main');
  const gh = (args) => execFileSync('gh', args, { encoding: 'utf8' });
  openIssues(jobs, { gh, runUrl: process.env.RUN_URL, sha: process.env.SHA });
}
