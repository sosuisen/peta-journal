# PetaJournal Build Guide

PetaJournal is two programs: the journal server (`journal/`) and the frontend
(`client/`). Both are written in Rust. Node.js 20+ is needed only for the end-to-end tests.

## Rust server (journal)

`journal/` holds the journal server (axum, rusqlite, tantivy, rmcp). It serves the
REST API, the SSE stream, the MCP tools and the web frontend on port 8087, and keeps
`journal.db`, `config.json` and the markdown folder under `~/.peta-journal`. It replaced the Java (Quarkus) server.

### Prerequisites

- `rustup`, with a C compiler for the bundled SQLite. `rust-toolchain.toml` sets the version of
  Rust, and rustup installs it on the first build.
- Network access during the first build: the Japanese dictionary (IPADIC) for the search
  index is downloaded by the `lindera-ipadic` crate and compiled into the binary. Set
  `LINDERA_BUILD_DICTIONARY_CACHE_DIR` to a directory to keep the built dictionary between
  clean builds.
- On Windows ARM64: install "C++ Clang Compiler for Windows" and "MSBuild support for
  LLVM(clang-cl) toolset" with the Visual Studio Installer, and run `cargo` in the Developer
  PowerShell for VS.

### Build and run

```powershell
cd peta-journal/journal
cargo build --release
./target/release/journal-server            # port 8087, data under ~/.peta-journal
```

Two scripts in `journal/journal-server` do the same from any folder. Each has an `.sh` twin for
macOS, Linux and Git Bash:

```powershell
./journal/journal-server/debug.ps1      # cargo run: builds the debug build and starts it
./journal/journal-server/release.ps1    # cargo build --release
```

Every app under `client/apps` has the same two scripts in its folder: `debug` builds the
debug build and starts the app, and `release` makes the release build. An app for one
system has only the scripts that can run there.

Every setting has a flag and an environment variable (the first column is the name the Java
server used in `application.properties`, kept for people with old notes):

| Former Java property | Flag | Environment variable |
|---|---|---|
| `quarkus.http.port` | `--port` | `PETAJOURNAL_PORT` |
| `petajournal.data.dir` | `--data-dir` | `PETAJOURNAL_DATA_DIR` |
| `petajournal.data.db` | `--db` | `PETAJOURNAL_DATA_DB` |
| `petajournal.index.dir` | `--index-dir` | `PETAJOURNAL_INDEX_DIR` |
| `petajournal.config.dir` | `--config-dir` | `PETAJOURNAL_CONFIG_DIR` |
| (none) | `--throwaway-dir` | (none) |
| `petajournal.export.interval` | `--export-interval` | `PETAJOURNAL_EXPORT_INTERVAL` |
| `petajournal.import.enabled` | `--import-enabled` | `PETAJOURNAL_IMPORT_ENABLED` |
| `petajournal.import.debounce-ms` | `--import-debounce-ms` | `PETAJOURNAL_IMPORT_DEBOUNCE_MS` |
| `petajournal.import.scan-interval` | `--import-scan-interval` | `PETAJOURNAL_IMPORT_SCAN_INTERVAL` |
| `petajournal.import.delete-prompt-cooldown` | `--import-delete-prompt-cooldown` | `PETAJOURNAL_IMPORT_DELETE_PROMPT_COOLDOWN` |
| (none) | `--import-copy-wait` | `PETAJOURNAL_IMPORT_COPY_WAIT` |
| (none) | `--export-overwrite-wait` | `PETAJOURNAL_EXPORT_OVERWRITE_WAIT` |
| `quarkus.http.cors.origins` | `--cors-origins` | `PETAJOURNAL_CORS_ORIGINS` |
| (none) | `--frontend-dir` | `PETAJOURNAL_FRONTEND_DIR` |

The server also serves the web frontend, so the app opens at `http://localhost:8087`
(see `docs/adr/adr-010-journal-server-serves-the-web-frontend.md`). It takes the files from the
first of these folders:

1. the folder given with `--frontend-dir` or `PETAJOURNAL_FRONTEND_DIR`
2. the `frontend/` folder beside the server executable

Under `cargo run`, `.cargo/config.toml` sets `PETAJOURNAL_FRONTEND_DIR` to
`client/apps/web-app/outliner-react/dist`, the folder `npm run build` of the React shell
writes. The executable started by hand (`./target/release/journal-server`) does not see that
setting: pass `--frontend-dir`, or copy `dist/` to `target/release/frontend/`. With neither
folder the server serves the API only, and logs `Frontend: not served` at startup.

The server reads the files from disk on every request. After a new build of the frontend,
reload the browser; the server need not restart.

`RUST_LOG` controls logging (default `info,tantivy=warn`), e.g. `RUST_LOG=journal_server=debug`.

The search index format is not the same as the Java server's Lucene index. On the first start
the server replaces a Lucene index in `~/.peta-journal/index` with a tantivy index and rebuilds
it from the database; the database itself is not changed.

### Tests

```powershell
cd peta-journal/journal
cargo test
```

`cargo test` runs the unit tests and two test binaries. `journal-server/tests/it/` holds the API
tests and the other integration tests. `journal-server/tests/mcp/` holds the MCP tests. Each
binary starts the server once on a free port with everything under a temporary directory.

## Rust frontend (client)

`client/` holds the frontend: a [Crux](https://github.com/redbadger/crux) core
(`libs/client-core`, the outline logic, tested without a browser) and the shells around it.

The web shell is in React (`apps/web-app/outliner-react`, ADR 079). Its core runs in wasm.
It replaced the Leptos shell, which replaced the Angular frontend.

### Prerequisites

- `rustup`. `rust-toolchain.toml` sets the version of Rust and adds the `wasm32-unknown-unknown`
  target.
- Node.js
- [wasm-pack](https://rustwasm.github.io/wasm-pack/): `cargo install wasm-pack`
- [cargo-deny](https://github.com/EmbarkStudios/cargo-deny): `cargo install cargo-deny --locked`.
  The client job runs `cargo deny check bans` in `client/`, the CI and the hook before a pull
  request alike.

The bridges (`client-web-bridge`, `client-native-bridge`, `client-shell-embedded`,
`client-shell-http`, `client-stickies`) and `outliner-emacs` use the core only through the facade
`libs/client-core-api`, which exports again what they may use (ADR 095). What should move into
the core is under `client_core_api::candidate`, and the fixtures of the tests under
`client_core_api::testing`, which only their `[dev-dependencies]` turn on. `client/deny.toml`
names the crates that may depend on `client-core` directly, so `cargo deny check bans` fails when
a bridge or `outliner-emacs` does. Only `client-api-http` and `client-api-embedded` still do: they
are no shell, and perform the effects of the core from the inside.

### Build and run

```powershell
cd peta-journal/client/apps/web-app/outliner-react
npm install                 # once
npm run build               # the files in dist/
```

`release.ps1` (on macOS and Linux: `release.sh`) in that folder does the same from any folder.
The journal server serves this `dist/` at `http://localhost:8087`; see "Build and run" of the
Rust server above. The README of the shell has the other commands, such as `npm run dev`.

### Tests

```powershell
cd peta-journal/client
cargo test                  # core (the ported service specs) and the shells
```

The Playwright suite in `client/apps/web-app/outliner-react/e2e/` drives the Rust server and
the React shell the way they run for the user. It builds the server with
`cargo build --release` and the shell with `npm run build` into `dist-e2e/`. Then it starts one
journal server on port 8187 that serves those files and the API:

```bash
cd peta-journal/client/apps/web-app/outliner-react/e2e
npm install
npx playwright install chromium   # downloads the browser once for each version of Playwright
npm run e2e
```

The CI runs the suite in the `outliner-react-e2e` job on Linux. The hook before a pull request
leaves the job to the CI, which runs it faster (#1343). `node scripts/checks.mjs run
outliner-react-e2e` runs the same steps on your machine. The browser has no window, and the
server has a port and a folder of its own, so the run touches neither your screen nor your notes.
Two runs at once on one machine fail: both want port 8187. The version of the browser follows
`@playwright/test` in `e2e/package-lock.json`. On Linux, the browser needs some packages of the
OS: `npx playwright install-deps chromium` installs them, and the CI does the same. When a
test fails in the CI, its trace is in the `outliner-react-e2e-test-results` artifact of the run.

The test server runs with `--throwaway-dir <a temporary directory>`. Its data, its search index,
its configuration and its markdown folder are all under that directory, and the server keeps the
markdown folder there whatever `config.json` or a client says, so its export never lands in the
markdown folder of `~/.peta-journal/config.json`. A global setup checks this before the first
test and refuses to run otherwise. The server takes connections from this machine only (`::1`
and `127.0.0.1`). Windows then does not ask to let it through the firewall, which it would ask for
each new path of the program (#1150). When starting a second server by hand for an experiment, start
it with `--throwaway-dir` too. With `--data-dir` alone it will export into your real markdown
folder.

### Coverage

Setup, once:

```
rustup component add llvm-tools-preview
cargo install cargo-llvm-cov --locked
```

After a change, read the coverage for the lines no test reaches:

```
cd peta-journal/client
cargo cov            # a table per file
cargo cov --html     # target/llvm-cov/html/index.html, line by line
```

`cargo cov` fails when less than 90% of the lines are covered. The lines are counted over all the
measured crates together. The CI runs it too, and in `journal` and `atlas` as well. A line no
test reaches is either removed, or given a test of the behaviour that needs it.

`cargo cov` is an alias in `.cargo/config.toml`. It measures `client-core`, `client-core-api`, `client-page-links`,
`client-api-http`, `client-api-embedded`, `outliner-emacs`, `client-native-bridge`, `client-shell-http`,
`client-shell-embedded`, `client-cloud-sync`, `client-stickies`, `client-web-bridge`, `shell-check` and
`app-icon`: every crate of the workspace. `scripts/verification.test.mjs` checks that no crate is
missing, and guards the floor and the files left out.

No file of `outliner-emacs` is left out. Its tests start the program itself, and `cargo cov`
measures that run too.

`cargo cov` turns on the feature `facet_typegen` of `client-native-bridge`, so the generation of
the types of the native shells is measured too.

### Types of the native shells

`libs/client-native-bridge` holds the core for a shell that is not written in Rust, such as the SwiftUI
shell (ADR 024). The types that cross to such a shell are generated from the Rust types:

```
cd peta-journal/client
cargo run -p client-native-bridge --features facet_typegen --bin codegen -- swift <folder>
cargo run -p client-native-bridge --features facet_typegen --bin codegen -- csharp <folder>
cargo run -p client-native-bridge --features facet_typegen --bin codegen -- kotlin <folder>
```

The first writes the Swift package `PetaTypes` under `<folder>/swift`, the second the C#
project `PetaTypes` under `<folder>/csharp`, and the third the Kotlin package
`com.sosuisha.petajournal.types` under `<folder>/kotlin`. The generated code is not kept in the
repository.

The C# and the Kotlin types are not written by the generator that Crux brings (facet_generate
0.19): its C# and its Kotlin do not compile for these types. `src/codegen.rs` calls a later version of the same generator
directly (ADR 028). The tests of the generation need the feature too:
`cargo test -p client-native-bridge --features facet_typegen`.

This crate has no way to the journal, and no entrance for another language. A crate above it
has both (ADR 036). `libs/client-shell-http` is the one for the shells that ask a journal
server: the SwiftUI and the WinUI shell. Its feature `ffi` adds the entrance (`src/ffi.rs`),
made with BoltFFI. `client/apps/native-app/stickies-mac/README.md` describes how the SwiftUI shell is built from both, and the
tools it needs. `client/apps/native-app/stickies-win/README.md` does so for the WinUI shell.

A type that crosses has `#[cfg_attr(feature = "facet_typegen", derive(facet::Facet))]`. The
generator reads the shape of the Rust type, not what serde writes. A type with a hand-written
`Serialize` has to write that same shape in bincode, as `PropertyValue` and `ItemPosition` do.

### Core of the Android and iOS shells

`libs/client-shell-embedded` holds the core for the Android and the iOS shell. It has no journal server to ask:
the journal core (`journal/journal-core`) runs inside the app (ADR 029). The shell
puts Markdown files into a folder of the app and calls `sync()`, which takes them in and makes
them found by the search. `sync()` also deletes the pages of the files that have gone, without
asking (ADR 030). Then it writes the pages that changed in the app to the folder, for the
shell to upload (ADR 031). `open` shows a page that is there, and `open_or_make` also makes
one that is not. Nothing runs at times of its own: no watcher, no scan, no export.

BoltFFI packs the crate for Android into its own `dist/android` (ADR 101), and the generator of
`client-native-bridge` writes the Kotlin types into the `dist/android` of that crate. The publish
stages of two jobs run them, on Linux:

```
cd peta-journal
node scripts/checks.mjs run client-shell-embedded-android
node scripts/checks.mjs run client-native-bridge-android
```

This needs the Android NDK (`ANDROID_NDK_HOME`) and the Rust targets `aarch64-linux-android` and
`x86_64-linux-android`. Add them inside the repository, so that they go to the version in
`rust-toolchain.toml`: `rustup target add aarch64-linux-android x86_64-linux-android`.
The build also needs libclang: the extension functions run on QuickJS, and `rquickjs` makes its
bindings for Android and iOS while it builds (ADR 122). `pack-android.sh` gives it the headers
of the NDK.

- Linux: the package of the system, as `sudo apt-get install libclang-dev`.
- Mac: nothing more. The libclang of Xcode is found by itself.
- Windows: install LLVM once (`winget install LLVM.LLVM`), and set `LIBCLANG_PATH` to its
  `bin` folder, as `C:\Program Files\LLVM\bin`.

`PETA_ANDROID_ABIS=x86_64` (or `arm64`) builds only that kind. The output is
`client/libs/client-shell-embedded/dist/android` (the libraries under `jniLibs`, and the class
that calls the core under `kotlin`) and `client/libs/client-native-bridge/dist/android/kotlin`
(the types of the border). It is not kept in the repository.
`client/apps/native-app/outliner-android/generate.ps1` (or `generate.sh`) copies both into the
`generated/` of the shell, and builds nothing.

The tests of the crate run on the development machine, with `cargo test -p client-shell-embedded`.

The iOS shell uses the same crate (ADR 034). On a Mac, the publish stages of two jobs pack the
crate with `boltffi pack apple --release` (`pack-apple.sh`), for a device, for the simulator and
for the Mac, into its `dist/apple`, and write the Swift types into the `dist/apple` of
`client-native-bridge` (ADR 101):

```
cd peta-journal
node scripts/checks.mjs run client-shell-embedded-apple
node scripts/checks.mjs run client-native-bridge-apple
```

This needs the Rust targets `aarch64-apple-ios` and `aarch64-apple-ios-sim`. Add them inside the
repository, so that they go to the version in `rust-toolchain.toml`: `rustup target add
aarch64-apple-ios aarch64-apple-ios-sim`. The output is
`client/libs/client-shell-embedded/dist/apple/PetaCore` and
`client/libs/client-native-bridge/dist/apple/swift/PetaTypes`.
`client/apps/native-app/outliner-ios/generate.sh` copies the core into the `generated/` of the
shell, and builds nothing. The SwiftUI shell takes its core from the `dist/apple` of
`client-shell-http` in the same way (`client-shell-http-apple`).

### Emacs frontend

`apps/emacs/outliner` is a second shell around the same core. It is a native program, and an Emacs
mode draws what it sends. `apps/emacs/outliner/README.md` describes the setup, the keys and the tests.

```powershell
cd peta-journal/client
cargo build --release -p outliner-emacs
```

`apps/emacs/outliner/release.ps1` does the same. `debug.ps1` builds the debug build and starts
Emacs with it. Both have an `.sh` twin.

## SwiftUI frontend (stickies-mac)

The shell for macOS, a Walking Skeleton so far: it opens one page and saves what is typed into an
item. `client/apps/native-app/stickies-mac/README.md` describes the tools, the build of the app and the tests. The
CI runs its tests and measures their coverage on macOS.

## WinUI frontend (stickies-win)

The shell for Windows. It is the same app as the SwiftUI shell: stickies that each show one page
(ADR 028). `client/apps/native-app/stickies-win/README.md` describes the tools, the build of the app and the tests.
On Windows, the publish stages of two jobs write the C# types of the border into the
`dist/csharp` of `client-native-bridge`, and pack the core with `boltffi pack csharp --release`
(`pack-csharp.ps1`) into the `dist/csharp` of `client-shell-http` (ADR 101):

```
cd peta-journal
node scripts/checks.mjs run client-native-bridge-csharp
node scripts/checks.mjs run client-shell-http-csharp
```

`client/apps/native-app/stickies-win/generate.ps1` copies both into the `generated/` of the
shell, and builds nothing.
The CI runs the tests of `PetaBorder` and measures their coverage. The tests of the windows do
not run in CI: they press real keys.

## Android frontend (outliner-android)

The shell for Android, in Kotlin with Jetpack Compose. It downloads the Markdown folder from
Dropbox, and a page is searched for and opened. Nothing is changed. The journal core runs
inside the app (ADR 029, ADR 030). `client/apps/native-app/outliner-android/README.md` describes the tools, the build of the app and the
tests. Its tests need a device or an emulator, and do not run in CI.

The App key of Dropbox and the folder in Dropbox are not kept in the repository. Write them
into the `gradle.properties` of your home folder (`~/.gradle/gradle.properties`), not into the
one of the app:

```
dropboxKey=<App key>
dropboxFolder=/PetaJournal
```

## iOS frontend (outliner-ios)

The shell for iOS, in Swift with SwiftUI. It does what the Android shell does, with the same
core inside the app (ADR 034). `client/apps/native-app/outliner-ios/README.md` describes the tools, the build of the
app and the tests. Its tests need a Mac, and those of the screen a simulator.

The module is beta (ADR 092): neither the hook before a pull request nor the CI runs its job, so
a change elsewhere may break it unseen. When you change it, run its job by hand
(`node scripts/checks.mjs run outliner-ios`) and write the result in the pull request. See
"Beta modules" below.

## Atlas (atlas)

`atlas` holds the two sides of an atlas: the crate `peta-atlas` in `src/`, which writes the
scene, and the scripts in `web/`, which draw it. The scene is the JSON that the two sides
agree on. A change to it changes both sides in one pull request (ADR 038).

### The crate

The server and the frontend both use the crate, and so can
another program that shows an atlas, such as a static site. It reads the outline of an
atlas page, a page whose `atlas` property is true (ADR 093), draws the marks of the atlas as
SVG, and writes the scene that `atlas.js` draws. Its features choose what is built:

- no feature: reading the outline only, as the server does
- `marks`: the SVG marks and the scene, as the frontend uses them
- `measure`: the width of a card from its label, for a card whose label is hidden. It
  measures in the font of the labels, `client/assets/NotoSansJP-Regular.ttf`.

```powershell
cd peta-journal/atlas
cargo test --all-features
```

### The scripts

`web/` holds what a page needs to draw an atlas. The crate does not read these files.

- `atlas.js`: draws the scene. It sets the global `AtlasCanvas`. It is built from
  `atlas.ts` (see below), and committed.
- `pixi.min.js`: PixiJS, the global `PIXI`. `atlas.js` needs it.
- `atlas-api.d.ts`: the types of `AtlasCanvas` as a page uses it. `atlas.ts` implements them,
  and the web shell reads them (`tsconfig.app.json`).

`atlas.ts` is the source of `atlas.js`. Change `atlas.ts`, never `atlas.js`, and build:

```powershell
cd atlas/web
npm ci
npm run build
```

`npm run build` is `tsc` alone: it checks the types and writes `atlas.js` beside `atlas.ts`.
No bundler, and no module: `atlas.js` stays a plain script that uses the global `PIXI`. The
types of `PIXI` come from the npm package `pixi.js` of the same version as `pixi.min.js`
(`pixi-global.d.ts`). The package is not loaded when `atlas.js` runs. Commit `atlas.ts` and the
built `atlas.js` together. The `atlas` job of the CI builds again, and fails on a type error or
when the built `atlas.js` differs from the committed one.

The web shell loads both in `src/atlasScripts.ts` of `client/apps/web-app/outliner-react`.
A page that only shows an atlas, such as a static site, needs the same two. Load
`pixi.min.js` first. The menus of the canvas are drawn with PixiJS alone, and the dialogs of
a text are HTML of the page that draws the canvas, so no @pixi/ui is needed.

`pixi.min.js` is the file that the npm package of PixiJS ships in `dist/`. To move to a new
version, install it in a scratch directory and copy the file over:

```powershell
mkdir pixi-build; cd pixi-build
npm i pixi.js@8
cp node_modules/pixi.js/dist/pixi.min.js <peta-journal>/atlas/web/pixi.min.js
```

Then set the same version of `pixi.js` in `atlas/web/package.json`, run `npm install` and
`npm run build` there, build the frontend, open an atlas, and check the drawing and a menu.

## CI

`.github/workflows/ci.yml` runs on each pull request, on each push to it, and on each push to
`main`. A new push to a pull request stops the run of the commit before it.

The `plan` job picks the jobs that the changed files touch, with the same rule as the hook before
a pull request (`node scripts/checks.mjs jobs`). The other jobs are skipped. A change only under
`docs/` runs the `guard` job only. The `ci` job waits for all the others, and fails if one of them
failed or was cancelled. The protection of `main` asks for this one check.

The jobs of every OS run. The repository is public, so the standard runners of GitHub cost
nothing, also on macOS. A larger runner would cost: none of the jobs uses one.

### Beta modules

A job of `scripts/checks.mjs` can be beta (`beta: true`, ADR 092). Neither the hook before a pull
request nor the CI runs a beta job, whatever files changed: the rule that picks the jobs
(`node scripts/checks.mjs jobs`) leaves it out. The hook and the `plan` job name the job that
they left out in one line, so that nobody takes the silence for a pass.

`outliner-ios` is the one beta job. What is gone is the regression test on every change: a
change of the Rust code of `client` or of `swift-shared` may break `outliner-ios`, even its build,
and no check tells. It shows when the module is changed next. `swift-shared` is still checked
by the job of `stickies-mac`.

The job and its steps stay. When you change a beta module, run its job by hand and write the
result in the pull request, as the required `ci` check does not show it:

```
node scripts/checks.mjs run outliner-ios
```

A flag needs the consent of the developer and an ADR. `scripts/verification.test.mjs` watches the
list of the beta jobs.

The CI can also be started by hand, from the Actions tab or with `gh workflow run CI --ref
<branch>`. By hand, each OS can be left out with an input, to wait less. The `guard` job runs
every time.

```
gh workflow run CI --ref <branch> -f macos=false                 # Linux and Windows
gh workflow run CI --ref <branch> -f linux=false -f macos=false  # only the Windows jobs
gh workflow run CI --ref <branch> -f ios_only=true               # only outliner-ios, and the guard
```

`ios_only` leaves out every other job, whatever the other inputs say. It is the only way to run
the beta job `outliner-ios` in the CI: no pull request and no push runs it, and neither does a
run by hand without `ios_only`.

The checks of each job are listed once, in `scripts/checks.mjs`: the format, the lint, the tests
and the coverage. The workflow only installs the tools, then runs `node scripts/checks.mjs run <job>`.
The mutation tests are not in the list. Run them on your machine before a pull request.

### The checks before a pull request

A Claude Code hook (`.claude/settings.json`, `.claude/hooks/verify-before-pr.mjs`) runs the same
checks before `gh pr create`. It runs the jobs that the commits of the branch touch. A failed check
stops the pull request. An error in the hook or in the checks stops it too. Claude Code would let
the command run if the hook only crashed.
The hook finds a failure before the CI does. It is not what proves the pull request: the
required `ci` check of the CI is (ADR 086). So the hook runs only the steps that this machine can
run, and leaves the rest to the CI:

- A beta job is not run at all (see "Beta modules" above). The hook names it in one line.
- A step for another OS is skipped. The hook does not use your Mac.
- A step that touches the screen (`screen: true` in `scripts/checks.mjs`) is skipped, as you could
  not use the PC meanwhile. It is the coverage step of `stickies-win`, which presses real keys.

A skipped step does not stop the pull request. The hook lists the skipped steps, and the CI of
the pull request runs them. The CI does not run a beta job: you run it by hand.
Every changed file counts, Markdown too: a test may read it as its data. Only the files under
`docs/` touch no job.

To see which jobs some files touch, or to run a job by hand:

```
node scripts/checks.mjs jobs journal/journal-core/src/lib.rs
node scripts/checks.mjs run todo
```

A job run by hand runs every step that it can, the steps on the screen too. On Windows, a step
for macOS runs on your Mac (see below).

The hook writes the output of each step into a log as it comes. To
watch the log while the hook runs, print its path for the commit at HEAD, then follow it:

```
node scripts/checks.mjs log
Get-Content -Wait <the path>    # PowerShell
tail -f <the path>              # bash
```

A job run by hand shows the output on the screen as it comes.

The hook uses the newer of main and the branch, for every file of the checks (the hook, its
setting, and `scripts/`). Claude Code runs the hook from the checkout where it started: pull main
there, or the hook stops the pull request. A pull while the hook runs does not hide an old hook: it
reads its own code when it starts. When main changed a file of the checks after the
branch left it, the hook stops until the branch takes main in. Then the hook and the list of
checks of the branch run, so a job that the branch adds runs too. `scripts/hook.test.mjs` tests
this.

Before the checks, the hook puts `docs/plans.md` back to its gear lines: the leading lines of the
form `YYYY-MM-DD ギア…`, kept as they are. When the file has more than them, the hook commits the
change in the checkout of the branch (`docs: put docs/plans.md back to the gear lines before the
pull request`) and pushes it to the upstream of the branch, with no force. The checks then run on
that commit, and the pull request does not change `docs/plans.md` when main has the gear lines
alone. Else the test list of a merged branch stays on main, and two branches made side by side
change the same lines (#1361).

- A file of gear lines alone, or no file, is left as it is.
- A file that starts with no gear line is left as it is too, and the hook says why: it cannot tell
  what to put back.
- A branch with no upstream stops the pull request, with no commit made. Push the branch
  (`git push -u origin <branch>`) in a command of its own, then make the pull request again: the
  hook runs before the whole command, so a push in the same command comes too late.
- A push that fails stops the pull request. The hook takes its commit back, so that the next try
  puts the file back and pushes again. Take in the upstream of the branch first.

A job run by hand on Windows runs its steps for macOS on your Mac over SSH, when you have one
(`scripts/mac.mjs`). Use it to try Swift code without waiting for the CI. The job is run there by
the list of checks of the same commit. A failure there fails the job. Nothing about the Mac is in
the repository. Set it up in your Git settings:

- A remote named `mac`, whose URL is a clone on the Mac that is used for the tests only
  (`git remote add mac <host>:<folder>`). The commit is pushed to a branch of its own there,
  `peta-verify-<commit>`, which is deleted after the job. No push is forced.
- An SSH that asks nothing. Put the key in the agent. On Windows, Git must use the SSH of
  Windows to read that agent: `git config --global core.sshCommand C:/Windows/System32/OpenSSH/ssh.exe`.

The commands run in the login shell of the Mac, so they find the tools of its PATH.

In a job run by hand, only a step for another OS that no machine ran is skipped, and reported:
with no Mac, or when the Mac cannot be reached. In the CI, such a step fails the job.
Any other step fails when what it needs is missing: a program, a file, or an environment
variable. The Emacs steps need two environment variables:

- `PETA_EMACS`: the `emacs` program, version 31. Not an `emacsclient` wrapper.
- `ELISP_FORMATTER`: the `elisp-formatter.el` of `sosuisen/elisp-formatter`, at the tag that
  `.github/workflows/ci.yml` checks out.

The hook reads these when Claude Code starts. Restart Claude Code after you set them.

On Windows, the build of memoview needs the MSBuild of Visual Studio. The hook finds it with
vswhere, or `MSBUILD` names it. That MSBuild needs the ".NET SDK" component of Visual Studio
(`Microsoft.NetCore.Component.SDK`): without it, it cannot resolve `Microsoft.NET.Sdk`.

On Windows ARM64, the checks need more, as the apps and their tests are x64:

- The x64 Rust of the version in `rust-toolchain.toml`, with its `llvm-tools-preview`:
  `rustup toolchain install <version>-x86_64-pc-windows-msvc --component llvm-tools-preview`.
  `client/libs/client-shell-http/pack-csharp.ps1`, the publish stage of the job
  `client-shell-http-csharp`, builds the core with it, as BoltFFI packs for x64 only. `cargo cov`
  measures with it too: the coverage of the aarch64 Rust of Windows does not work (llvm-profdata
  takes none of its `.profraw` files, "symbol name is empty"). Both pick it by themselves, under
  emulation, unless `RUSTUP_TOOLCHAIN` is set.
- The .NET runtimes of the target frameworks of the tests, for arm64: `MemoView.Tests` is
  `net10.0`, and runs in the arm64 `dotnet`.
- Emacs: GNU Emacs for Windows is x64 only, and runs under emulation.

## Development Workflow

1. Build the frontend: `./client/apps/web-app/outliner-react/release.ps1` (or `release.sh`)
2. Start the journal server: `./journal/journal-server/debug.ps1` (or `debug.sh`)
3. Open `http://localhost:8087`

After a change to the frontend, run the script again and reload the browser. The journal
server keeps running. After a change to the server, stop it with Ctrl+C and run `debug` again.
The startup log says `Frontend: <folder>` when the server serves the frontend, and
`Frontend: not served` when it does not.

The debug server reads and writes the same data as daily use (`~/.peta-journal`). To try
something without touching that data, give another port and a throwaway folder:

```powershell
cd peta-journal/journal
cargo run -- --port 8088 --throwaway-dir <a folder>
```

Then open `http://localhost:8088`. The data, the search index, the configuration and the
markdown folder are all under that folder (`data/`, `index/`, `config/`, `markdown/`), and the
server refuses a markdown folder outside it, even one given on the settings screen. It takes
connections from this machine only. Do not start it with `--data-dir` alone: it would export
the pages you try into the markdown folder of `~/.peta-journal/config.json` (ADR 002).

## Daily use

`./release-all.ps1` (or `release-all.sh`) at the root of the repository brings everything up to
date for daily use. It pulls, closes the apps, and stops the journal server with Ctrl+C. Then the
modules that the apps use publish their `dist/` (ADR 101), such as the bridges. It runs
`node scripts/checks.mjs publish` with the jobs of the apps. That command finds the modules from
the `uses` of those jobs, and runs their publish stages. Then it makes the release builds of
every app for this system. It copies `dist/` of the web frontend to
`journal/target/release/frontend/`. It copies `dist/` of todo to `apps/todo/` of the config
folder (ADR 073). The config folder is `~/.peta-journal`, or `PETAJOURNAL_CONFIG_DIR` when it is
set. Then it starts the server. When port 8087 answers, it opens `http://localhost:8087` and
`http://localhost:8087/apps/todo/` in the browser, and starts PetaStickies. Pass `-NoPull` (or
`--no-pull`) to build what is checked out. When `git pull` changes the script itself, it starts
the new version of the script again.

On Windows, `release-all.ps1` also closes and builds MemoView and the Windows PetaStickies. It
skips the build of the Emacs frontend while that program runs: close the PetaJournal buffers in
Emacs and run the script again.

### By hand

To start the web version for daily use by hand, make the release builds and start the
executable:

```powershell
cd peta-journal
node scripts/checks.mjs publish outliner-react

cd client/apps/web-app/outliner-react
npm run build

cd ../../../../journal
cargo build --release
./target/release/journal-server --frontend-dir ../client/apps/web-app/outliner-react/dist
```

Open `http://localhost:8087`. The data is under `~/.peta-journal`.

The development build and the release build of the frontend both go to the same `dist/`. While
the server for daily use reads `dist/` directly, `npm run build` for development changes the
screen of daily use too. When you develop and use PetaJournal on the same PC, copy the contents
of `dist/` to `journal/target/release/frontend/` instead of passing `--frontend-dir`, and start
the server with no flags. This is also the layout for distribution:

```
journal-server (journal-server.exe on Windows)
frontend/
  index.html
  index-<hash>.js
  ...
```

To update:

- The frontend only: run `npm run build` again, copy the contents of `dist/` again if you use
  `frontend/`, and reload the browser.
- The server: stop it, run `cargo build --release` again, and start it again.

