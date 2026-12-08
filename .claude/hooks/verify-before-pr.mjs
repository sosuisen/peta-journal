// A PreToolUse hook of Claude Code. Before a pull request is created, it runs the checks of the CI
// (scripts/checks.mjs) for the jobs that the branch changes. A failed check stops the creation.
//
// Why a hook: the CI runs only after the pull request is made. The hook finds a failure before
// it is made, without waiting for the CI. The required `ci` check of the CI is what proves that
// every job passed on every OS (ADR 086), but for a beta job, which nothing runs (ADR 092).
//
// - A command that makes a pull request is `gh pr create` (or `gh pr new`), a POST to `.../pulls`
//   through `gh api`, or the mutation createPullRequest through `gh api graphql`, however gh is
//   written: with its global flags, a path, quotes, or words before it (`env`, `sudo`, `time`, ...)
//   (#1819). A command that may run gh in a way that cannot be read (`bash -c`, `eval`, `xargs`, a
//   variable) is taken as one when the words of a pull request are in what it runs. Words that are
//   only written (in quotes, in a here-document, in a comment, such as a commit message) run
//   nothing (#1317). Not seen: a script file that runs gh, and an alias of gh.
// - Only a pull request of this repository is checked (#1295): the one that the command names
//   (`-R`, `--repo`, GH_REPO, the path of gh api), or else the one of the folder where gh runs.
//   That folder is the folder of the session after each `cd` of the command, and its checkout is
//   the one checked.
// - The changes are those of the commits since the base branch (`--base` of the command that makes
//   the pull request, or main). A pull request of another branch than the one checked out
//   (`--head`) is stopped, and so is one through gh api whose head cannot be read (#1819).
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
//   answer exits with 2: an error, a promise that never settles. A command that cannot be read (an
//   input that is not JSON, an error of the reader) is stopped only when it has the word gh, and
//   let pass otherwise, so that a broken reader does not stop every command (the developer
//   decided, 2026-12-08). Checks that run past DEADLINE are stopped with a "deny", before the
//   timeout of the setting, for a Claude Code too old to read `onFailure`. The programs that the
//   steps started are not stopped.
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

// --- Reading a command (#1317, #1819) ---
// The reader comes from the hook of flatmarkdown (its PR #88), which took this hook as its start.

// The words of a pull request, in what a program that the hook cannot read runs
const PR_WORDS = /\bpr\s+(?:create|new)\b|createPullRequest/;
const PR_WORDS_ALL = new RegExp(PR_WORDS.source, 'g');
// The letters that no command needs, which may hide a word from this reader
const CONTROL = /[\0-\x08\x0b\x0c\x0e-\x1f\x7f]/;
// A variable or a parameter: what it holds is set elsewhere, and may be anything
const VARIABLE = /\$[A-Za-z_{@*#?!0-9]/g;
// The words that run the command after them, with the options of each that take a value
const PREFIXES = {
  '!': [],
  '{': [],
  if: [],
  then: [],
  else: [],
  elif: [],
  do: [],
  while: [],
  until: [],
  command: [],
  builtin: [],
  exec: ['-a'],
  time: [],
  nohup: [],
  env: ['-u', '-C', '-S', '--unset', '--chdir', '--split-string'],
  sudo: ['-u', '-g', '-h', '-p', '-C', '-D', '-r', '-t', '-U', '--user', '--group'],
  doas: ['-u', '-C'],
  nice: ['-n', '--adjustment'],
  ionice: ['-c', '-n', '-p'],
  timeout: ['-s', '-k', '--signal', '--kill-after'],
  stdbuf: ['-i', '-o', '-e'],
  setsid: [],
  unbuffer: [],
};
// The commands that run another command given as text or from their input, which the hook cannot
// read through
const OPAQUE = new Set(['bash', 'sh', 'zsh', 'dash', 'ksh', 'fish', 'pwsh', 'powershell', 'cmd', 'eval', 'source', '.', 'xargs', 'parallel', 'watch', 'script', 'su']);

// The simple commands of a shell command line, each with `runs`, the part with every quoted text,
// comment and here-document blanked, `text`, the same part as it was written but for its comments
// and the bodies of here-documents, `at`, where it starts, and `line`, what `readLine` gives
function commandParts(command, line = readLine(command)) {
  const parts = [];
  let start = 0;
  for (let i = 0; i <= line.runs.length; i++) {
    if (i < line.runs.length && !/[\n|;&()`]/.test(line.runs[i])) continue;
    parts.push({ runs: line.runs.slice(start, i), text: line.code.slice(start, i), at: start, line });
    start = i + 1;
  }
  return parts;
}

// Whether the part at `at` comes right after a substitution, `$(...)` or backquotes, that stands
// where the name of a command goes: `` `which gh` pr create ``, but not `echo $(date) pr create`
// and not a substitution in quotes
function afterNamingSubstitution(runs, at) {
  const close = at - 1;
  let open = -1;
  if (runs[close] === '`') {
    open = runs.lastIndexOf('`', close - 1);
  } else if (runs[close] === ')') {
    let depth = 0;
    for (let k = close; k >= 0; k--) {
      if (runs[k] === ')') depth++;
      else if (runs[k] === '(' && --depth === 0) {
        open = runs[k - 1] === '$' ? k - 1 : -1;
        break;
      }
    }
  }
  if (open < 0) return false;
  let from = open;
  while (from > 0 && !/[\n|;&()`]/.test(runs[from - 1])) from--;
  // Before it, only the words that run the command after them, or nothing
  return commandWords(shellWords(runs.slice(from, open))).words.length === 0;
}

// Reads a command line as the shell does, once from the start to the end. Gives:
// - `runs`: the command with the inside of each quoted text, each comment and the body of each
//   here-document turned into spaces, so that every place keeps its index. A command substitution,
//   `$(...)` or backquotes, runs wherever it is (in double quotes, in a here-document whose end word
//   is not quoted), so it is read with the same rules as the line, and kept
// - `code`: the command with only the comments and the bodies blanked
// - `ends`: the places that end a command of the line itself, outside every substitution
// - `bodies`: where each here-document whose body has the words of a pull request starts (`<<`)
// - `open`: whether a here-document with the words of a pull request has no line of its end word
function readLine(command) {
  const n = command.length;
  // By UTF-16 units, as the indexes of the string: `[...s]` would split by code points
  const runs = command.split('');
  const code = command.split('');
  const ends = new Uint8Array(n + 1);
  ends[n] = 1;
  const bodies = [];
  const pending = [];
  let open = false;
  // A line break in a quoted text is blanked too: it ends no command. The breaks between the
  // lines of a comment or a body are not in what is blanked
  const blank = (out, from, to) => {
    for (let k = from; k < to; k++) out[k] = ' ';
  };
  // `$((...))` and `((...))`: arithmetic, where `<<` is a shift, not a here-document. From the
  // first parenthesis, gives the index after the one that closes it
  const skipArithmetic = (i) => {
    let depth = 0;
    let j = i;
    do {
      if (command[j] === '(') depth++;
      else if (command[j] === ')') depth--;
      j++;
    } while (j < n && depth > 0);
    return j;
  };

  // Code from `i` up to `stop` (`)` of `$(`, or a backquote). Gives the index of the stop, or n
  function readCode(i, stop, outer) {
    let depth = 0;
    while (i < n) {
      const c = command[i];
      if (c === stop && (stop === '`' || depth === 0)) return i;
      if (c === '\\') {
        // A backslash at the end of a line joins the lines
        runs[i] = ' ';
        if (command[i + 1] === '\n') {
          runs[i + 1] = ' ';
          code[i] = ' ';
          code[i + 1] = ' ';
        }
        i += 2;
      } else if (c === '#' && (i === 0 || /[\s;&|()`]/.test(command[i - 1]))) {
        const end = command.indexOf('\n', i);
        const to = end < 0 ? n : end;
        blank(runs, i, to);
        blank(code, i, to);
        i = to;
      } else if (c === '$' && command[i + 1] === "'") {
        // $'...' takes `\'` as a quote in the text
        let j = i + 2;
        while (j < n && command[j] !== "'") j += command[j] === '\\' ? 2 : 1;
        blank(runs, i + 2, Math.min(j, n));
        i = j + 1;
      } else if (c === "'") {
        const end = command.indexOf("'", i + 1);
        const close = end < 0 ? n : end;
        blank(runs, i + 1, close);
        i = close + 1;
      } else if (c === '"') {
        i = readText(i + 1, '"', false) + 1;
      } else if (command.startsWith('$((', i)) {
        i = skipArithmetic(i + 1);
      } else if (command.startsWith('((', i) && (i === 0 || /[\s;&|(`]/.test(command[i - 1]))) {
        i = skipArithmetic(i);
      } else if (command.startsWith('$[', i)) {
        // The old form of arithmetic
        const end = command.indexOf(']', i);
        i = end < 0 ? n : end + 1;
      } else if (command.startsWith('$(', i)) {
        i = readCode(i + 2, ')', false) + 1;
      } else if (c === '`') {
        i = readCode(i + 1, '`', false) + 1;
      } else if (command.startsWith('<<', i) && command[i + 2] !== '<') {
        const word = command.slice(i + 2, i + 258).match(/^(-?)[ \t]*(\\?)(["']?)([\w.-]+)\3/);
        if (word) {
          pending.push({ end: word[4], tabs: word[1] === '-', quoted: Boolean(word[2] || word[3]), at: i });
          i += 2 + word[0].length;
        } else {
          i += 2;
        }
      } else if (c === '\n' && pending.length > 0) {
        if (outer) ends[i] = 1;
        i = readBodies(i + 1);
      } else {
        if (c === '(') depth++;
        if (c === ')') depth--;
        if (outer && /[\n;&|()]/.test(c)) ends[i] = 1;
        i++;
      }
    }
    return n;
  }

  // Text up to `close` (a double quote, or the end of a line of a here-document) where only the
  // substitutions run. The text is blanked in `runs`, and in `code` too when it is a `body`. Gives
  // the index of the close, or n
  function readText(i, close, body) {
    let from = i;
    const flush = (to) => {
      blank(runs, from, to);
      if (body) blank(code, from, to);
    };
    while (i < n && command[i] !== close) {
      if (command[i] === '\\') {
        i += 2;
      } else if (command.startsWith('$((', i)) {
        i = skipArithmetic(i + 1);
      } else if (command.startsWith('$(', i)) {
        flush(i);
        i = readCode(i + 2, ')', false) + 1;
        from = i;
      } else if (command[i] === '`') {
        flush(i);
        i = readCode(i + 1, '`', false) + 1;
        from = i;
      } else {
        i++;
      }
    }
    flush(Math.min(i, n));
    return Math.min(i, n);
  }

  // The bodies of the here-documents of the line before, from `line`: one after another, each up to
  // its line of the end word. Gives the index after the last
  function readBodies(line) {
    for (const doc of pending.splice(0)) {
      let words = false;
      let closed = false;
      while (line < n) {
        const next = command.indexOf('\n', line);
        const stop = next < 0 ? n : next;
        const text = command.slice(line, stop);
        if ((doc.tabs ? text.replace(/^\t+/, '') : text) === doc.end) {
          blank(runs, line, stop);
          blank(code, line, stop);
          line = stop + 1;
          closed = true;
          break;
        }
        words ||= PR_WORDS.test(text);
        if (doc.quoted) {
          blank(runs, line, stop);
          blank(code, line, stop);
          line = stop + 1;
        } else {
          line = readText(line, '\n', true) + 1;
        }
      }
      if (words) bodies.push(doc.at);
      // A body with no line of its end word runs to the end of the command, as in the shell.
      // It may be a `<<` read wrong, which hid commands: the words of a pull request in it are
      // taken as run
      if (words && !closed) open = true;
    }
    return line;
  }

  readCode(0, undefined, true);
  return { runs: runs.join(''), code: code.join(''), ends, bodies, open };
}

// The first index of the sorted `list` that is `from` or more
function firstFrom(list, from) {
  let low = 0;
  let high = list.length;
  while (low < high) {
    const mid = (low + high) >> 1;
    if (list[mid] < from) low = mid + 1;
    else high = mid;
  }
  return low;
}

// Whether a program that the hook cannot read, in the command of the line that starts at `at`, may
// be given the words of a pull request. It looks only at what is run, not at comments and the bodies
// of here-documents, and only at that command of the line, with the bodies that it reads: a commit
// message or a comment elsewhere that tells of `gh pr create` runs nothing. When the command uses a
// variable, the words may be set anywhere in the line, so the whole line is looked at. Each answer
// takes a search of lists made once, so that a long line is read at once
function opaqueReader(line) {
  const n = line.code.length;
  // The end of the command of the line that goes on at each place
  const endAt = new Int32Array(n + 1);
  endAt[n] = n;
  for (let k = n - 1; k >= 0; k--) endAt[k] = line.ends[k] ? k : endAt[k + 1];
  const words = [...line.code.matchAll(PR_WORDS_ALL)].map((m) => [m.index, m.index + m[0].length]);
  const starts = words.map(([start]) => start);
  const variables = [...line.code.matchAll(VARIABLE)].map((m) => m.index);
  const anywhere = words.length > 0;
  const within = (list, from, to) => {
    const k = firstFrom(list, from);
    return k < list.length && list[k] < to;
  };
  return (at) => {
    const end = endAt[at];
    if (within(variables, at, end)) return anywhere;
    const k = firstFrom(starts, at);
    return (k < words.length && words[k][1] <= end) || within(line.bodies, at, end);
  };
}

// The letters that a backslash tells in $'...'
const ESCAPES = { a: '\x07', b: '\b', e: '\x1b', E: '\x1b', f: '\f', n: '\n', r: '\r', t: '\t', v: '\v' };

// The words of a part of a command, as the shell passes them on: quotes and backslashes taken away.
// A comment ends them. A quote that is not closed runs to the end
function shellWords(text) {
  const words = [];
  let word;
  let i = 0;
  const add = (s) => (word = (word ?? '') + s);
  while (i < text.length) {
    const c = text[i];
    if (/\s/.test(c)) {
      if (word !== undefined) words.push(word);
      word = undefined;
      i++;
    } else if (c === '#' && word === undefined) {
      break;
    } else if (c === '\\') {
      if (text[i + 1] !== '\n') add(text[i + 1] ?? '');
      i += 2;
    } else if (c === '$' && text[i + 1] === "'") {
      // $'...': a backslash tells a letter
      let j = i + 2;
      let s = '';
      while (j < text.length && text[j] !== "'") {
        if (text[j] === '\\' && j + 1 < text.length) {
          s += ESCAPES[text[j + 1]] ?? text[j + 1];
          j += 2;
        } else {
          s += text[j];
          j++;
        }
      }
      add(s);
      i = j + 1;
    } else if (c === "'") {
      const end = text.indexOf("'", i + 1);
      const close = end < 0 ? text.length : end;
      add(text.slice(i + 1, close));
      i = close + 1;
    } else if (c === '"') {
      let j = i + 1;
      let s = '';
      while (j < text.length && text[j] !== '"') {
        if (text[j] === '\\' && '"\\$`'.includes(text[j + 1])) {
          s += text[j + 1];
          j += 2;
        } else {
          s += text[j];
          j++;
        }
      }
      add(s);
      i = j + 1;
    } else {
      add(c);
      i++;
    }
  }
  if (word !== undefined) words.push(word);
  return words;
}

// The words from the command that runs, past the assignments and the words that run the command
// after them (`env X=1`, `sudo -u me`, `timeout 60`). `env` holds the variables set on the way
function commandWords(given) {
  const env = {};
  let words = given;
  let i = 0;
  for (;;) {
    while (i < words.length && /^[A-Za-z_]\w*=/.test(words[i])) {
      const at = words[i].indexOf('=');
      env[words[i].slice(0, at)] = words[i].slice(at + 1);
      i++;
    }
    const word = words[i];
    if (word === undefined || !Object.hasOwn(PREFIXES, word)) break;
    i++;
    while (i < words.length && words[i].startsWith('-') && words[i] !== '-') {
      // `env -S "gh pr create"` splits its value into the command it runs
      const split = word === 'env' && words[i].match(/^(?:-S|--split-string)(?:=?(.+))?$/);
      if (split) {
        const value = split[1] ?? words[i + 1] ?? '';
        words = [...words.slice(0, i), ...shellWords(value), ...words.slice(i + (split[1] === undefined ? 2 : 1))];
        break;
      }
      if (PREFIXES[word].includes(words[i])) i++;
      i++;
    }
    // The duration of timeout
    if (word === 'timeout' && i < words.length) i++;
  }
  return { env, words: words.slice(i) };
}

// The name of a program, without its folder and the .exe of Windows
const programName = (word) => word?.split(/[\\/]/).pop().replace(/\.exe$/i, '').toLowerCase();

// The value of a flag of `args`: `--base x`, `--base=x`, `-B x`, `-Bx`, or undefined. The search
// stops at `--`
function flagValue(args, long, short) {
  for (let i = 0; i < args.length && args[i] !== '--'; i++) {
    const a = args[i];
    if (a === long || a === short) return args[i + 1];
    if (a.startsWith(`${long}=`)) return a.slice(long.length + 1);
    if (short && a.startsWith(short) && a.length > 2) return a.slice(2).replace(/^=/, '');
  }
  return undefined;
}

// What `gh <args>` does about a pull request: undefined for nothing, or
// { how: 'pr' | 'api', repository, base, head, headKnown }.
// Only `pr create`, `pr new` and `api` are read. Any other word after gh makes no pull request as
// far as the hook can tell: a command of gh, a help topic, or an alias or an extension. A list of
// the commands of gh would make the hook run the jobs before each new command of a newer gh, and
// an alias may stand for any words, so its name tells nothing.
// `gh pr create --help` is checked too: `-h` may be the value of a flag (`--title -h`)
function readGh(args) {
  let i = 0;
  // The global flags before the command
  while (i < args.length && args[i].startsWith('-')) i += args[i] === '-R' || args[i] === '--repo' ? 2 : 1;
  const globalRepository = flagValue(args.slice(0, i), '--repo', '-R');
  const sub = args[i];
  const rest = args.slice(i + 1);
  if (sub === 'pr') {
    let j = 0;
    while (j < rest.length && rest[j].startsWith('-')) j += rest[j] === '-R' || rest[j] === '--repo' ? 2 : 1;
    if (rest[j] !== 'create' && rest[j] !== 'new') return undefined;
    return {
      how: 'pr',
      repository: flagValue(rest, '--repo', '-R') ?? globalRepository,
      base: flagValue(rest, '--base', '-B'),
      head: flagValue(rest, '--head', '-H'),
      headKnown: true,
    };
  }
  if (sub === 'api') return readApi(rest, globalRepository);
  return undefined;
}

// The flags of gh api that take a value
const API_VALUE_FLAGS = ['-X', '--method', '-f', '--raw-field', '-F', '--field', '-H', '--header', '--input', '-q', '--jq', '-t', '--template', '--hostname', '--cache', '-p', '--preview'];

// What `gh api <args>` does about a pull request. gh api sends a POST when it is given fields or
// an input, unless the method says otherwise. A GET of the list of pull requests, with a query
// (`pulls?head=...`) or without, makes none
function readApi(args, globalRepository) {
  let path;
  let method;
  let input = false;
  const fields = [];
  for (let i = 0; i < args.length; i++) {
    const a = args[i];
    let flag;
    let value;
    if (a.startsWith('--') && a.includes('=')) {
      flag = a.slice(0, a.indexOf('='));
      value = a.slice(a.indexOf('=') + 1);
    } else if (/^-[A-Za-z]./.test(a) && API_VALUE_FLAGS.includes(a.slice(0, 2))) {
      flag = a.slice(0, 2);
      value = a.slice(2).replace(/^=/, '');
    } else if (API_VALUE_FLAGS.includes(a)) {
      flag = a;
      value = args[++i] ?? '';
    } else if (a.startsWith('-')) {
      continue;
    } else {
      path ??= a;
      continue;
    }
    if (flag === '-X' || flag === '--method') method = value.toUpperCase();
    if (['-f', '-F', '--field', '--raw-field'].includes(flag)) fields.push(value);
    if (flag === '--input') input = true;
  }
  if (path === undefined) return undefined;
  const [where, query] = path.replace(/^\//, '').split('?');
  const at = where.replace(/\/$/, '');
  // A query of GraphQL from a file may be the mutation too
  if (at === 'graphql') {
    const creates = fields.some((f) => f.includes('createPullRequest') || /^query=@/.test(f));
    return creates ? { how: 'api', repository: globalRepository, headKnown: false } : undefined;
  }
  const pulls = at.match(/^repos\/([^/]+)\/([^/]+)\/pulls$/);
  if (!pulls) return undefined;
  const post = method ? method === 'POST' : query === undefined && (fields.length > 0 || input);
  if (!post) return undefined;
  const field = (name) => fields.find((f) => f.startsWith(`${name}=`))?.slice(name.length + 1);
  return {
    how: 'api',
    repository: pulls[1].startsWith('{') ? globalRepository : `${pulls[1]}/${pulls[2]}`,
    base: field('base'),
    head: field('head'),
    headKnown: field('head') !== undefined,
  };
}

// What a part of a command does about a pull request: undefined for nothing, `{ how: 'maybe' }`, or
// what `readGh` gives, with the variables set before the command. `mayRun` is what `opaqueReader`
// gives
function readPart({ runs, text, at, line }, mayRun) {
  if (!runs.trim()) return undefined;
  const { env, words } = commandWords(shellWords(text));
  const name = programName(words[0]);
  // A substitution may name gh: `` `which gh` pr create ``
  if (words[0] === 'pr' && readGh(words) && afterNamingSubstitution(line.runs, at)) return { how: 'maybe', env };
  if (name === 'gh') {
    const read = readGh(words.slice(1));
    return read && { ...read, env };
  }
  if (OPAQUE.has(name) || words[0]?.startsWith('$')) {
    if (mayRun(at) || (name === 'xargs' && words.some((w) => programName(w) === 'gh'))) return { how: 'maybe', env };
  }
  // gh after words that this hook does not know (`find -exec`, `ssh host`)
  const k = words.findIndex((w, j) => j > 0 && programName(w) === 'gh');
  return k > 0 && readGh(words.slice(k + 1)) ? { how: 'maybe', env } : undefined;
}

// The part of a command that makes a pull request, and what it does, or undefined
function pullRequestOf(command) {
  const line = readLine(command);
  const parts = commandParts(command, line);
  // A here-document that runs to the end with the words of a pull request, or a letter that no
  // command needs in those words: what the shell makes of it is not read
  if (line.open || (CONTROL.test(command) && PR_WORDS.test(command.replace(new RegExp(CONTROL.source, 'g'), '')))) {
    return { parts, made: 0, pr: { how: 'maybe', env: {} } };
  }
  const mayRun = opaqueReader(line);
  for (let made = 0; made < parts.length; made++) {
    const pr = readPart(parts[made], mayRun);
    if (pr) return { parts, made, pr };
  }
  return undefined;
}

// The folder where a command runs: the folder of the session, moved by each `cd` or `pushd` before
// it. A folder that is not there is passed over, as `cd` fails and the rest is not run
function folderOf(parts, cwd) {
  let folder = cwd;
  for (const part of parts) {
    if (!part.runs.trim()) continue;
    const { words } = commandWords(shellWords(part.text));
    if (!['cd', 'pushd'].includes(words[0]) || words[1] === undefined) continue;
    let to = words[1];
    if (to.startsWith('~')) to = homedir() + to.slice(1);
    // Git Bash on Windows writes C:\x as /c/x
    if (process.platform === 'win32') to = to.replace(/^\/([a-zA-Z])(?=\/|$)/, '$1:');
    const next = resolve(folder, to);
    if (existsSync(next)) folder = next;
  }
  return folder;
}

// Where the pull request goes (#1295): the folder where gh runs, and the repository on GitHub, as
// `owner/name` in lower case. The repository is the one that the command names (`-R`, `--repo`,
// the path of gh api, GH_REPO in the command or around it), or else the one of the folder.
// Undefined when there is none: gh fails then
function targetOf({ parts, made, pr }, cwd) {
  const folder = folderOf(parts.slice(0, made), cwd);
  const named = nameOf(pr.repository ?? pr.env.GH_REPO ?? process.env.GH_REPO);
  return { folder, repository: named ?? repositoryOf(folder) };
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

// The word gh, as a program: not `ghost`, `--high` or `sigh-gh`
const GH_WORD = /(?:^|[^\w-])gh(?:[^\w-]|$)/;

let raw = '';
let input;
let pullRequest;
try {
  raw = readFileSync(0, 'utf8');
  input = JSON.parse(raw);
  pullRequest = pullRequestOf(input.tool_input?.command ?? '');
} catch (e) {
  // The command could not be read. A pull request needs gh, so only a command with the word gh is
  // stopped: an error of this reader must not stop `git status` in every session (the developer
  // decided, 2026-12-08, #1819). The command is looked at as written, or the raw input when it is
  // not JSON
  const command = input?.tool_input?.command;
  const text = input === undefined ? raw : typeof command === 'string' ? command : JSON.stringify(command ?? '');
  if (!GH_WORD.test(text)) process.exit(0);
  process.stderr.write(`PRの前の検証が、ghのコマンドを読めませんでした。PRを止めます。\n${e?.stack ?? e}\n`);
  process.exit(2);
}
if (pullRequest === undefined) process.exit(0);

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
const target = targetOf(pullRequest, input.cwd ?? process.cwd());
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

// The base and the head are read from the arguments of the command that makes the pull request
// alone: `git checkout -B x`, or `--base x` in the text of the body, names neither (#1819)
const { pr } = pullRequest;
if (pr.how === 'api' && !pr.headKnown) {
  answer('deny', 'gh apiのPRのheadが、コマンドから読めません（-f head=<ブランチ>で渡してください）。検証するブランチが分からないので、PRを止めます。');
}
// The commits checked are those of the branch checked out here. A pull request of another branch
// would hold other commits than the ones checked
if (pr.head !== undefined) {
  let branch;
  try {
    branch = git(root, 'symbolic-ref', '-q', '--short', 'HEAD');
  } catch {
    branch = undefined; // a detached HEAD
  }
  if (pr.head.split(':').pop() !== branch) {
    answer(
      'deny',
      `PRのhead（${pr.head}）が、このチェックアウトのブランチ（${branch ?? 'なし'}）と違います。検証するのは、このチェックアウトのコミットです。${pr.head}のチェックアウトで、PRを作り直してください。`,
    );
  }
}
const base = pr.base ?? 'main';
// The base goes to git: a name that starts with `-` would be taken as an option
if (!/^[\w.][\w./-]*$/.test(base)) {
  answer('deny', `PRの土台（${base}）が、ブランチの名として読めません。--baseにブランチの名を渡して、PRを作り直してください。`);
}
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
