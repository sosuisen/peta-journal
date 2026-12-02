// Finds the references from a module to the internal implementation of another module (ADR 100,
// #1482). scripts/verification.test.mjs runs it in the `guard` job.
//
// A module is a folder with a build definition (BUILD_FILES), or one of EXTRA_MODULES. A file
// belongs to the deepest module that holds it; a file in no module belongs to its own folder.
// From each module, what points outside its folder is taken out of:
// - the build definitions: `.package(path:)` of Swift, `ProjectReference` and `Compile Include`
//   of C#, `file:` dependencies and `scripts` of package.json, `include` of tsconfig, the source
//   folders of Gradle, each `*output` of boltffi.toml (a write: never outside the crate, not even
//   into the dist/ of another module, which only that module makes);
// - the scripts (*.sh, *.ps1) and the sources: the paths that leave the folder through `../` or a
//   variable for the folder of the script, and the builds of another crate (`-p <crate>`,
//   `--manifest-path`). In the sources, a path in any quotes (a template literal without `${`),
//   and the string pieces of `join()` or `resolve()` after their first argument, taken from the
//   folder of the file, such as the `resolve.alias` of a vite config (#1504).
// A reference is to the internal implementation when it points into the folder of another module
// outside its `dist/` (its sources, the border files committed there, or what is written there),
// or to the output of a build (`target/`). It may point into the `dist/` of another module, what
// that module publishes (ADR 101), to the root folder of another module as a package
// (`.package(path:)`, `ProjectReference` to its build definition), and to what is in no module
// (rust-toolchain.toml).
//
// The `dist/` of a module is made only by its own publish steps, the stages of its job in
// scripts/checks.mjs (ADR 101). So the build procedure of a module (its scripts, the `scripts` of
// package.json, build.gradle.kts) must not run `checks.mjs run <job>` for a job whose `dir` is
// outside the module and that has a publish stage (a step with `publish: true`). Running a job
// without one publishes nothing. The jobs are read from the text of scripts/checks.mjs: a key of
// two spaces of indent, then its `dir: '...'`, up to the next such key. The path dependencies of
// Cargo are not read: Cargo takes only a library crate by them.
//
// The references for tests only are not read: the test projects and the e2e folders, the files of
// tests, of coverage and of mutation testing, `devDependencies`, and the scripts of package.json
// for them. `[dev-dependencies]` are left out with the path dependencies of Cargo.
//
// What it cannot see: a path read from an environment variable or from a setting, a path built
// while the program runs (from pieces that are not one string literal, but for the string pieces
// of `join()` and `resolve()`; nor from a folder found while it runs, such as a root searched
// upward, or a first argument that is not the folder of the file), a folder that a script
// enters before a relative path (only the variables for the folder of the script are followed),
// and a reference written in a kind of file that is not read here. Of the publish steps, it sees
// only `checks.mjs run <job>` written in one piece: not the commands of a publish stage copied
// into a build procedure (but for the builds of another crate), not a job named by a variable, and
// not a run through another script outside the module (such as one in scripts/).

import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { posix } from 'node:path';

const BUILD_FILES = /(^|\/)(Cargo\.toml|package\.json|[^/]+\.csproj|Package\.swift|project\.yml|build\.gradle\.kts)$/;

// The folders that are modules without a build definition: the Emacs Lisp app
export const EXTRA_MODULES = ['client/apps/emacs/outliner/lisp'];

// What is for tests only: its references are not read
const FOR_TESTS = /(^|\/)(tests?|Tests|e2e|[^/]*[.-]tests?|[^/]*\.Tests)(\/|$)|\.test\.|(^|\/)[^/]*(coverage|mutation|mutants|stryker|vitest|playwright)[^/]*$/i;

const TOOLS = 'client/tools/';

const SOURCES =/\.(el|rs|ts|tsx|js|mjs|swift|kt|cs)$/;
const SCRIPTS = /\.(sh|ps1)$/;

const within = (folder, path) => folder === '' || folder === '.' || path === folder || path.startsWith(`${folder}/`);

const deepest = (folders, path) =>
  folders.filter((folder) => within(folder, path)).sort((a, b) => b.length - a.length)[0];

// The modules, and the name of the crate of each Cargo.toml with a [package]
export function modulesOf(root, files) {
  const read = (f) => readFileSync(`${root}/${f}`, 'utf8');
  const crates = {};
  const modules = [...EXTRA_MODULES];
  for (const file of files.filter((f) => BUILD_FILES.test(f))) {
    const folder = posix.dirname(file);
    if (file.endsWith('Cargo.toml')) {
      const name = read(file).match(/^\[package\][^[]*?^name\s*=\s*"([^"]+)"/m);
      // A workspace alone is not a module: its crates are
      if (!name) continue;
      crates[name[1]] = folder;
    }
    if (!modules.includes(folder)) modules.push(folder);
  }
  return { modules, crates };
}

// The paths in a script, with the variables for the folder of the script put in
function scriptPaths(text) {
  const here = '@HERE@';
  const vars = { here, PSScriptRoot: here };
  let body = text
    .replace(/\$\(cd "\$\(dirname "\$0"\)" && pwd\)/g, here)
    .replace(/\$\(dirname "\$0"\)/g, here);
  for (let round = 0; round < 5; round++) {
    for (const [name, value] of Object.entries(vars)) {
      body = body.replace(new RegExp(`\\$\\{?${name}\\b\\}?`, 'g'), value);
    }
    body = body.replace(/\(?Join-Path (\S+?) '([^']*)'\)?/g, '$1/$2');
    for (const m of body.matchAll(/^\s*\$?(\w+)\s*=\s*["']?(@HERE@[^"'\s]*)["']?\s*$/gm)) vars[m[1]] = m[2];
  }
  return tokens(body);
}

const tokens = (text) =>
  [...text.matchAll(/[^\s"'`;()|&<>,=]+/g)]
    .map((m) => m[0])
    .filter((t) => t.startsWith('@HERE@') || /(^|[/\\])\.\.([/\\]|$)/.test(t));

const crateBuilds = (text) => [
  ...[...text.matchAll(/\bcargo\b[^\n]*?\s(?:-p|--package)\s+([\w-]+)/g)].map((m) => ({ crate: m[1] })),
  ...[...text.matchAll(/--manifest-path[ =]["']?([^\s"']+)/g)].map((m) => ({ path: m[1] })),
];

// The jobs of scripts/checks.mjs, by name, with their folders
function jobsOf(root) {
  let text;
  try {
    text = readFileSync(`${root}/scripts/checks.mjs`, 'utf8');
  } catch {
    return {};
  }
  // Each job runs from its key to the next key of the same indent. Only a job with a publish stage
  // (`publish: true`) publishes (#1494)
  return Object.fromEntries(
    text
      .split(/^(?=  '?[\w-]+'?: \{)/m)
      .map((block) => block.match(/^  '?([\w-]+)'?: \{[^]*?^    dir: '([^']*)'/m))
      .filter(Boolean)
      .filter((m) => /\bpublish: true\b/.test(m.input))
      .map((m) => [m[1], m[2]]),
  );
}

const jobRuns = (text) =>
  [...text.matchAll(/checks\.mjs[\s"'),]*run[\s"',]+([\w-]+)/g)].map((m) => ({ job: m[1], text: `checks.mjs run ${m[1]}` }));

// A tsconfig may have comments on lines of their own and commas at the end of a list
const jsonc = (text) => JSON.parse(text.replace(/^\s*\/\/.*$/gm, '').replace(/\/\*[\s\S]*?\*\//g, '').replace(/,(\s*[\]}])/g, '$1'));

// The references of one file: paths relative to its folder or to the repository, and crates
function referencesOf(file, text) {
  const dir = posix.dirname(file);
  const resolveFrom = (from, p) => posix.normalize(posix.join(from, p.replace(/\\/g, '/').replace(/^@HERE@\/?/, '')));
  const refs = [];
  const add = (path, kind = 'path', from = dir) => refs.push({ to: resolveFrom(from, path), kind, text: path });
  const name = posix.basename(file);

  if (SCRIPTS.test(file)) {
    for (const p of scriptPaths(text)) add(p);
    for (const b of crateBuilds(text)) b.crate ? refs.push({ crate: b.crate, text: `-p ${b.crate}` }) : add(b.path);
    refs.push(...jobRuns(text));
  } else if (name === 'package.json') {
    const json = JSON.parse(text);
    for (const [, spec] of Object.entries(json.dependencies ?? {})) {
      if (spec.startsWith('file:')) add(spec.slice(5), 'package');
    }
    for (const [key, script] of Object.entries(json.scripts ?? {})) {
      if (FOR_TESTS.test(key) || /^(test|coverage|mutants|e2e)/.test(key)) continue;
      for (const p of tokens(script)) add(p);
      for (const b of crateBuilds(script)) b.crate ? refs.push({ crate: b.crate, text: `-p ${b.crate}` }) : add(b.path);
      refs.push(...jobRuns(script));
    }
  } else if (/(^|\/)tsconfig[^/]*\.json$/.test(file)) {
    for (const p of jsonc(text).include ?? []) add(p);
  } else if (name === 'Package.swift') {
    for (const m of text.matchAll(/\.package\(\s*path:\s*"([^"]+)"/g)) add(m[1], 'package');
  } else if (name.endsWith('.csproj')) {
    for (const m of text.matchAll(/<ProjectReference\s+Include="([^"]+)"/g)) add(m[1], 'package');
    for (const m of text.matchAll(/<(Compile|None|Content|EmbeddedResource)\s+Include="([^"]+)"/g)) add(m[2]);
  } else if (name === 'build.gradle.kts') {
    for (const m of text.matchAll(/(?:srcDirs?|directories\.add)\(\s*"([^"]+)"/g)) add(m[1]);
    refs.push(...jobRuns(text));
  } else if (name === 'boltffi.toml') {
    // Where BoltFFI writes: into another module, even into its dist/, which only that module makes
    for (const m of text.matchAll(/^\s*\w*output\s*=\s*"([^"]+)"/gm)) add(m[1], 'write');
  } else if (SOURCES.test(file)) {
    for (const m of text.matchAll(/(["'`])((?:(?!\1)[^\\\n]|\\.)*\.\.[/\\](?:(?!\1)[^\\\n]|\\.)*)\1/g)) {
      if (!m[2].includes('${')) add(m[2]);
    }
    // The pieces of a path joined by `join()` or `resolve()`, from the folder of the file
    for (const m of text.matchAll(/\b(?:join|resolve)\(\s*[\w.]+\s*((?:,\s*(?:'[^'\n]*'|"[^"\n]*")\s*)+)\)/g)) {
      const pieces = [...m[1].matchAll(/'([^'\n]*)'|"([^"\n]*)"/g)].map((p) => p[1] ?? p[2]);
      const path = pieces.join('/');
      if (path.split(/[/\\]/).includes('..')) add(path);
    }
  }
  return refs;
}

// Why a reference is to the internal implementation of another module, or undefined
function internal(ref, owner, { modules, crates, jobs }) {
  if (ref.job !== undefined) {
    const folder = jobs[ref.job];
    return folder !== undefined && !within(owner, folder) ? `runs the publish stage of the job ${ref.job} of ${folder}` : undefined;
  }
  if (ref.crate !== undefined) {
    const folder = crates[ref.crate];
    // A tool of the developer (client/tools/) makes files that are kept in the repository, such
    // as the icons: no build runs it
    if (folder?.startsWith(TOOLS)) return undefined;
    return folder && !within(owner, folder) ? `builds ${folder} from its sources` : undefined;
  }
  if (within(owner, ref.to)) return undefined;
  if (ref.kind === 'write') {
    const into = deepest(modules, ref.to);
    if (into === undefined) return `writes outside ${owner}`;
    return within(into, owner) ? undefined : `writes into ${into}`;
  }
  const parts = ref.to.split('/');
  const target = parts.indexOf('target');
  if (target >= 0) {
    // A crate may run its own program from the target/ of its workspace
    const program = parts[target + 2]?.replace(/\.exe$/, '');
    const ownCrate = Object.entries(crates).find(([, folder]) => folder === owner)?.[0];
    return program !== undefined && program === ownCrate ? undefined : 'the output of a build';
  }
  const other = deepest(modules, ref.to);
  if (other === undefined || within(other, owner)) return undefined;
  // What the other module publishes (ADR 101)
  if (within(`${other}/dist`, ref.to)) return undefined;
  if (ref.kind === 'package' && (ref.to === other || BUILD_FILES.test(ref.to) && posix.dirname(ref.to) === other)) return undefined;
  return `inside ${other}`;
}

// Each file whose references are read, with its module, its text and its references
function* referencesIn(root) {
  const files = execFileSync('git', ['ls-files'], { cwd: root, encoding: 'utf8' }).split('\n').filter(Boolean);
  const found = { ...modulesOf(root, files), jobs: jobsOf(root) };
  const testModules = found.modules.filter((m) => FOR_TESTS.test(`${m}/`));
  for (const file of files) {
    if (!(SCRIPTS.test(file) || SOURCES.test(file) || BUILD_FILES.test(file) || /(^|\/)(tsconfig[^/]*\.json|boltffi\.toml)$/.test(file))) continue;
    if (FOR_TESTS.test(file) || testModules.some((m) => within(m, file))) continue;
    if (file.startsWith('scripts/') || file.startsWith('.github/')) continue;
    const owner = deepest(found.modules, file) ?? posix.dirname(file);
    let text;
    try {
      text = readFileSync(`${root}/${file}`, 'utf8');
    } catch {
      continue;
    }
    yield { file, owner, found, refs: referencesOf(file, text) };
  }
}

// Each reference to the internal implementation of another module, as
// `<file>: <reference> (<why>)`, in the order of the files
export function internalDependencies(root) {
  const result = [];
  for (const { file, owner, found, refs } of referencesIn(root)) {
    for (const ref of refs) {
      const why = internal(ref, owner, found);
      const line = `${file}: ${ref.text} (${why})`;
      if (why && !result.includes(line)) result.push(line);
    }
  }
  return result;
}

// Each runtime reference by a path from a module to outside its folder (ADR 100 (4) 2), as
// { file, to, text }: `to` is the path it points to, from the root of the repository. A write
// (boltffi.toml) is no reference to what the module uses, nor a build of a crate (`-p`), which the
// check above finds, nor the run of a job
export function outsideReferences(root) {
  const result = [];
  for (const { file, owner, refs } of referencesIn(root)) {
    for (const ref of refs) {
      if (ref.to === undefined || ref.kind === 'write' || within(owner, ref.to)) continue;
      if (ref.to.startsWith('..')) continue;
      result.push({ file, to: ref.to, text: ref.text });
    }
  }
  return result;
}
