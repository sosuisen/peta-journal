# outliner-react

The web shell of PetaJournal in React (ADR 079, ADR 080). The core runs in wasm
(`client/libs/client-web-bridge`). This shell draws the rows and the panels that the core
sends, and does the operations of the screen that the core asks for.

## Build

The journal server serves `dist/` of this folder at `http://localhost:8087` by default
(`journal/.cargo/config.toml`). It needs Node.js, and the wasm of the core and the types of the
border, which `client-web-bridge` publishes in its `dist/` (ADR 101), and the declarations of the
canvas of the atlas (`atlas-api.d.ts`) and its scripts (`atlas.js` and `pixi.min.js`), which
`atlas/web` publishes in its `dist/` (#1487, #1504). This
shell does not build them. Make them first at the root of the repository, with
[wasm-pack](https://rustwasm.github.io/wasm-pack/) installed, and again after a change of the
core, of the bridge or of those files of `atlas/web`:

```
cargo install wasm-pack
node scripts/checks.mjs run client-web-bridge   # at the root: writes client/libs/client-web-bridge/dist
node scripts/checks.mjs run atlas-web           # at the root: writes atlas/web/dist
./release.ps1    # npm install, then npm run build (on macOS and Linux: release.sh)
```

`npm run build` copies them from those `dist/` first, and stops, telling how to make them, when
one is not there. `node scripts/checks.mjs run outliner-react` makes those `dist/` itself before
its checks. The server need not restart: reload the browser after the build.

## Commands

```
npm install
npm run border   # copies the wasm and the types of the border from the dist/ of client-web-bridge,
                 # and atlas-api.d.ts, atlas.js and pixi.min.js from the dist/ of
                 # atlas/web into src/atlas
npm run dev      # runs `border` first, then the Vite dev server
npm test         # the tests, in jsdom
npm run lint
npm run format
```

The tests draw the components in jsdom with Testing Library. A fake wasm
(`src/test/shell.ts`) stands in for the bridge. The real `Core` of `src/core.ts` runs on it,
so the tests also read and write the JSON of the border.

The e2e tests in `e2e/` drive the built shell in a real browser, with Playwright, against a real
journal server. `BUILD.md` tells how to run them. The CI runs them in a job of their own,
`outliner-react-e2e`. The hook before a pull request leaves that job to the CI, which runs it
faster (#1343): run it by hand with `node scripts/checks.mjs run outliner-react-e2e` to find a
failure before the CI does.

## Coverage and mutation testing

After a change, read the coverage for the lines no test reaches:

```
npm run coverage   # a table per file, and coverage/index.html line by line
```

`npm run coverage` fails when less than 90% of the lines are covered, and the CI runs it. A line
no test reaches is either removed, or given a test of the behaviour that needs it.

Before a PR, run the mutation testing of Stryker on the files the PR changed:

```
npm run mutants -- --mutate src/screen.ts,src/core.ts
npm run mutants -- --mutate "src/OutlineItem.tsx:1-345"   # a part of a large file
```

The report is in `reports/mutation/index.html`. The whole app takes about 4 minutes.

These files are left out of both:

- `src/wasm/` and `src/border/`: they are copied from the dist/ of `client-web-bridge`.
  `src/atlas/` (copied from the dist/ of `atlas/web`) has only declarations and scripts in
  JavaScript, which neither counts.
- `src/test/` and the tests.
- `src/layout.ts`: it measures where the browser lays out text. jsdom lays nothing out, so no
  test can check it. It is checked in a real browser. Agreed on 2026-11-23.
- `src/main.tsx`: the entry point, which loads the wasm and puts the app in `#root`.

The reasons are also in `vitest.config.ts` and `stryker.config.mjs`.

Some mutants are left alive on purpose:

- the text of an error or a log message
- a React `key`
- the dependency list of an effect whose values never change
- a font size or another value of the layout
- a mutant that gives the same result, as setting the value of a textarea to the value it has
