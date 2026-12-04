# shell-check

Checks that the shells go through the core and treat its values as it does. The checks are of
two kinds (ADR 090). The static checks, S1 to S4, read the sources of the shells (ADR 064). The
dynamic checks, D1 and D2, are common tests that every shell runs on examples that the core
writes (ADR 089). For them, this crate checks that every shell has the tests.

`cargo test` runs the checks on this repository, on the machine of the developer and in CI
(`tests/repository.rs`). It checks every shell that has rules in `rules/`, and every boundary
that has rules in `rules/s1/`. When a check finds something, the test fails and prints what it
found.

The `client` job of `scripts/checks.mjs` runs this `cargo test`. A change to the web shell alone
does not pick that job, so the `outliner-react` job runs S2 and the check of the common tests
of the web shell itself (`cargo run -q -p shell-check -- s2 outliner-react` and
`cargo run -q -p shell-check -- common outliner-react`). `scripts/verification.test.mjs` checks
that a change to the sources of any shell with rules picks a job that runs its S2, and that a
change to its sources, the folders of its `tests` or the files of its common tests picks a job
that runs its check of the common tests. It also checks that a change to the sources or the
rules of any boundary of S1 picks a job that runs S1. The client job is picked by a change to
`journal/` too, so its `cargo test` runs S1 on `journal-server`, which is in another workspace:
S1 only reads its sources. S1 has no boundary in `client/` any more (ADR 095).

To run a check by hand:

```
cd peta-journal/client
cargo run -q -p shell-check -- s1 journal-server
cargo run -q -p shell-check -- s2 stickies-mac
cargo run -q -p shell-check -- common stickies-mac
```

The exit code is 0 when the check found nothing, 1 when it found something, and 2 when it
could not run.

To run a check on an older commit, check the commit out in another folder and pass it with
`--root <folder>`. The rules are read from this crate unless `--rules <folder>` names others.

## The rules

The rules are TOML files in `rules/`, one for each shell, named after the shell.
`rules/core.toml` holds what is the same for every shell. Each entry that leaves something out
gives the reason in one line.

The rules of S1 are in `rules/s1/`, one for each boundary into a core, named after the
boundary. `rules/s1/core.toml` holds the paths that every boundary into each core may use.

## S1: a boundary uses only the paths of the core that its rules name

A boundary is the Rust code through which a shell calls a core. S1 has one: the REST and MCP of
`journal-server` (`src/presentation/`) into `journal_core`.

The bridges of `client/` into `client_core` (`client-web-bridge`, `client-native-bridge`,
`client-shell-embedded`, `client-shell-http`, `client-stickies`) had rules of S1 until ADR 095.
They now depend on the facade `client-core-api`, not on `client-core`, so the compiler keeps
them to what the facade exports again: a type or a call that they need at the top, and a
judgement that should move into the core under `client_core_api::candidate`. cargo-deny fails
when another crate depends on `client-core` directly (`client/deny.toml`). A test of the facade
fails when its `src/lib.rs` holds anything but `pub use`.

S1 reads the paths of the core in the `sources` of each, and prints each path that is
under no entry of `rules/s1/core.toml` or of the rules of the boundary as `outside: <path>`. A
path is under an entry when the entry is the path or begins it at a `::`: `journal_core::dto`
allows `journal_core::dto::ItemFields`, not `journal_core::dtos`.

The rules of a boundary name the core (`core`), the folders (`sources`), and two lists, each
entry with its reason in one line:

- `allowed`: a type or a call that the boundary needs, such as a type of its border.
- `candidate`: a judgement that the boundary makes today and that should move into the core.
  It passes until it moves.

S1 prints an entry of these two lists that no path uses as `unused: <entry>`, so that an entry
goes when the core takes the judgement over. The entries of `rules/s1/core.toml` are never
unused: a boundary need not use them all.

A path is read where it is written. The examples are of `client_core`, for which S1 was first
written; S1 reads the paths of whichever core the rules name in `core`:

- In a `use`, with its groups, nested groups, `self`, `*` and `as`:
  `use client_core::{drag::{DragMove, ItemDrag}, typing::{self, Typing}}` names
  `client_core::drag::DragMove`, `client_core::drag::ItemDrag` and `client_core::typing::Typing`.
  `pub use` is the same.
- Anywhere else, without a `use`, such as `client_core::util::utf16::chars_of_utf16(...)` in an
  expression or `Changes<client_core::RichText>` in a type.
- Through a name that a `use` gives: after `use client_core as cc;`, `cc::view::Row` is
  `client_core::view::Row`. After `use client_core::screens::atlas::{self as core_atlas};`,
  `core_atlas::GroupLook` is `client_core::screens::atlas::GroupLook`, and the module
  `client_core::screens::atlas` that the `use` names is no path of its own.

The same name inside another name, as in `my_client_core`, or after another path, as in
`other::client_core`, is no path of the core. A name that a `use` gives holds in the file of
the `use` only. The check reads text, not types: a dependency renamed in `Cargo.toml`, or a glob
that brings names in bare (`use client_core::view::*;` and then `Row`), is not followed. The glob
itself is a path (`client_core::view::*`), which must be allowed. A path that the boundary
exports again, as `pub use client_core::changes::Panel;` does, is checked where it is exported,
not where `crate::Panel` is used.

The comments go first, as for S2. The tests are not read: an item under `#[cfg(test)]`, such as
`mod tests { ... }`, and the file and folder of a module under it, such as the `tests.rs` and
`tests/` of `#[cfg(test)] mod tests;`, or the file of its `#[path = "..."]`. Why: a test builds
its fixtures with the core, such as `client_core::testing`, and ships no judgement to the user.
The `tests/` folder of a crate is outside `sources`. Only `#[cfg(test)]` itself is known; a
`#[cfg(all(test, ...))]` is read as code.

## S2: every kind of `Event` is named

S2 reads the kinds of `Event` from `client/libs/client-core/src/app.rs`. Each kind must be
named in the sources of the shell, or be in an exclusion list with its reason. It prints each
kind that is neither as `missing: <kind>`. It prints each name in an exclusion list that is no
kind of `Event` as `unknown exclusion: <name>`.

`rules/core.toml` excludes the kinds that the core sends to itself, such as an answer of the
server. The rules of a shell exclude the kinds that this shell need not name.

The check reads text, not types. It reads each source without its comments first, so a name
in a comment does not count. A comment is a line comment (`//`) or a block comment (`/* */`);
in Swift, Kotlin and Rust a block comment may hold others. A comment mark in a string, such as
the `//` of `"https://..."`, starts no comment. The strings are read simply: in `"`, and in
TypeScript in `'` and `` ` `` too. A string in `"` or `'` ends at the end of its line, so a
multi-line string, such as `"""` of Swift and Kotlin, is read as code after its first line. A
comment mark in it then hides the rest of its line. Where this goes wrong, S2 prints a kind as
missing; it can let a kind pass only when a comment that it takes as code names it.

In Swift, a kind is named as an implicit member, such as `.pasteText`, given first to a function
whose first parameter is an `Event`, such as `send(.pasteText(...))` after
`func send(_ event: Event)`. A member of another enum with the same name, given to another
function, does not count: the `.undo` of `onKey?(.undo)` and of `selection(.undo)`, or the
`.typed` of `typed(.typed(...))`. A call of another function of the same name, such as the
`send` of `objectWillChange`, counts too.

In C# and Kotlin, a kind is named as a nested class of `Event`, such as `Event.PasteText(...)`.
`Event` must be a whole name: the `Back` of `KeyEvent.Back` does not count.

In TypeScript, a kind is named as the string under the key `kind` of the object given to
`send`, such as `core.send({ kind: 'PasteText', ... })`, or as the generated function that makes
it, such as `eventPasteText(...)`. The same string under another key, in an object inside, or in
an object given to another function, such as the `Typed` of `core.typed({ kind: 'Typed', ... })`,
does not count.

In Rust, a kind is named as a variant of `Event`, such as `Event::PasteText { ... }`. `Event`
must be a whole name: the `Open` of `SseEvent::Open` does not count. The Emacs outliner is
checked in its Rust part only: the Lisp sends the lines of `src/protocol.rs`, and the Rust part
makes an `Event` of each.

The `language` of the rules of a shell is `swift`, `csharp`, `kotlin`, `typescript` or `rust`.
It also says which files are read: `.swift`, `.cs`, `.kt`, `.ts` and `.tsx`, or `.rs`. In
TypeScript the tests, `.test.ts` and `.test.tsx`, are not read.

The `skipped` folders of the rules of a shell are not read, though they are under `sources`.
They hold what is not the shell's own code, such as the types generated from the core, which
name every kind.

## The time waits of the screen tests

A screen test that waits a fixed time (`Task.Delay`, `Thread.sleep`, `usleep`,
`waitForTimeout`, ...) is slow on a fast machine and fails on a slow one. It should wait until
the screen is in the state it expects (issue 1602, proposal 3 of the study of issue 1262).

`[waits]` of the rules of a shell names the folders of its screen tests as `tests`, and lists
the time waits that they hold today in groups, `[[waits.allowed]]`, each with its `reason` in
one line and the number of its waits in each file (`waits`, by the path from the root). The
check counts the waits in each file and prints a line for each file where the count is not the
sum of its groups:

- `new time wait: <file>: <n> waits, <m> allowed`: a wait came in. Wait for a state instead.
- `fewer time waits: <file>: ...; lower the count`: a wait went out. Lower its count, so that
  it does not come back.

The waits are calls, chosen by the `language` of the rules: `Task.Delay(` and `Thread.Sleep(`
in C#; `Task.sleep(`, `Thread.sleep(`, `usleep(`, `sleep(`, `.asyncAfter(` and `.run(until:`
in Swift; `Thread.sleep(`, `SystemClock.sleep(`, `delay(` and `.postDelayed(` in Kotlin;
`.waitForTimeout(` and `setTimeout(` in TypeScript; `thread::sleep(` and `time::sleep(` in Rust.
A name must not follow another name or a `.`, so `usleep(` is no `sleep(` and
`test.setTimeout(` is no `setTimeout(`. The comments go first, as for S2. A wait through a
function of the tests, such as a fixed `Settle`, counts once, where the function calls the wait.
The files that git ignores are not read, as the packages that `npm ci` puts in
`e2e/node_modules`: git is asked (`git ls-files --ignored`), so `.gitignore` is the one list of
them, and the check runs in a git repository.

`tests/repository.rs` runs the check on every shell with screen tests, in the `cargo test` of
`client/`. The Emacs shell has no `[waits]` yet. To run it by hand:

```
cargo run -q -p shell-check -- waits stickies-win
```

## The common tests

`rules/core.toml` names the common tests under `[common]`, each with the file of its examples
in `common/`. Every shell says, for each common test, one of these in its rules:

- `test`: the file of its test, from the root of the repository.
- `pending`: the issue that writes the test. The shell passes until then.
- `excluded`: why the shell needs no such test, in one line.

`[common]` of a shell also names, as `tests`, the folders whose tests the test tool of the shell
runs. The check prints a line for each of these:

- A common test of which the shell says none of the three, or more than one.
- A `pending` with 0 as the issue.
- A name that is no common test of `rules/core.toml`.
- A test file that is not there.
- A test file that the test tool does not run: it is outside the folders of `tests`, or in
  TypeScript its name does not end in `.test.ts` or `.test.tsx`.
- A Rust test file that no `mod` in its folder declares, so cargo does not build it. The Emacs
  shell may name a test in Lisp (`.el`) too, which ERT runs and no `mod` declares.
- A test file that does not name the file of its examples, so it cannot read them.

The test itself checks that it ran every example of the file. `scripts/verification.test.mjs`
checks that the job of every shell runs its tests, in `COMMON_TESTS_STEP`.

### The files of the examples

The core writes them, with a part for each border. `list-changes.json` (D1) has the part `web`,
as the JSON of facet that the web shell reads, and the part `native`, as the bincode of `Changes`
in hexadecimal that the native shells read. The examples are in
`client-core/src/changes/examples.rs`.

`list-changes.json` has the part `emacs` too, for the Lisp of the Emacs shell, which applies the
changes of the rows to a buffer. The lists before and after, and the changes, are the same
examples of the core. The Rust of the shell writes them in the form of its own border
(`client/apps/emacs/outliner/src/tests/list_examples.rs`): each of the rows before, the changes
and the rows after is the text of a line of the rows (`Outbound::Rows`), and the rows before and
after are a `Reset`. A test of ERT hands the line of the rows before and the line of the changes
to the Lisp as the shell would. It then holds three things against the rows after: the rows
that the Lisp keeps, the ids of the rows in the buffer in their order, and the text of the
buffer with its looks.

`border-web.json` and `border-native.json` (D2) hold values of `Changes` and `Event`, in the
parts `changes` and `events`: as the text of the JSON of facet (`json`) for the web shell, and as
the bincode in hexadecimal (`bytes`) for the native shells. A shell reads each with its generated
types, writes it back, and expects what it began with. The values come from the description of
the types (`client-core/src/changes/samples.rs`): one for each variant of `Event`, and more until
every variant of every enum inside is held, with the numbers at their edges and texts that are
hard to carry. A test of each crate checks that every variant is held.

A test of the crate of each border fails when its part is not the examples of the core:
`client-web-bridge` for `web`, `client-native-bridge` for `native`, `outliner-emacs` for `emacs`.
To write the parts again after the examples or the types of the border changed, run in `client/`:

```
PETA_WRITE_EXAMPLES=1 cargo test -p client-web-bridge -p client-native-bridge examples
PETA_WRITE_EXAMPLES=1 cargo test -p outliner-emacs list_examples
PETA_WRITE_EXAMPLES=1 cargo test -p client-native-bridge --features facet_typegen --test border_examples
```

`border-emacs.json` (D2) is not written by the core: the border of the Emacs shell is its own,
the JSON Lines between its Rust and its Lisp (ADR 078). The Rust of the shell writes the part
`outbound`: lines that it sends to the Lisp (`Outbound` of `src/protocol.rs`), each as the text
of the line (`line`). The lines come from the samples of the core too
(`client/apps/emacs/outliner/src/tests/border_examples.rs`), so they hold every kind of line and
every variant of every enum inside. But every number is 1, not an edge (`small_samples`): the
Lisp does at once what a line says, and a place at the edge of the numbers is in no buffer. The
part `texts` holds every text that the samples use. A test of the crate fails when the file is
not these examples. A test of ERT begins each example with rows that have the texts as their
ids, so that the numbers and the texts of a line name a row. It hands the line to the Lisp as
the shell would, and expects no error, one call of the function of its kind, and lists that can
be drawn. To write the file again after the samples or the types of the lines changed, run in
`client/`:

```
PETA_WRITE_EXAMPLES=1 cargo test -p outliner-emacs border_examples
```

The lines that the Lisp sends (`Inbound`) have no examples. The Lisp writes them by hand, from
keys that nothing generates, so there is nothing of the Rust types to hold a line of the Lisp
against. The tests of ERT check what each command sends, and the E2E tests send the lines to
the real shell.

`races.json` holds the states that the core has not confirmed, arriving out of order (ADR 104,
decision 5). It is not of a border: its values are ids, bodies, numbers and keys, which every
shell reads alike, so the core writes it once
(`client-core/src/tests/race_examples.rs`). Each example has a `start` and `steps`. A step by
`user`, `os` or `core` is what the test does to the shell; a step by `shell` is what the shell
must do then. The test drives the core of the harness through the steps and writes down what the
core sends, so no value of the core is written by hand.

- The part `told` (the common test `told-races`): a row of the core tells the last number that
  the shell gave a body of the item (`told`). The shell writes the body of the row into its field
  only when `told` is its last number (`overwrite`), and `field` is the text of the field after.
- The part `focus` (the common test `focus-races`): the core orders to focus an editor
  (`focusEditor`), with the keys it held (`replayKeys`), and says whether it holds keys
  (`keyRelayHolding`). The shell gives a key pressed while the core holds keys to the core
  (`keyHeld`), and, after the field took the keyboard (`keyboardTaken`), puts the keys of the
  order into it (`insertKeys`) and only then answers the order (`answer`). An order where the
  core puts the cursor anew tells where (`cursor`), as the view model does: the shell puts the
  cursor there by the request of the view model, and the test needs no more of it. A step with
  `does` is what only the core hears of: the server answers, or the user does what the core
  handles, such as a join. The shell only writes it down: what follows comes from the core
  (ADR 104, 3a).
- The part `renamed` (the common test `renamed-races`): the core gives an item a new id
  (`renamed`, `from` and `to`), and the shell still tells a body with the old id (`tell`). The
  core saves the body on the new id (`saved`), and the row of the new id tells the number
  (`row`).
- The part `move` (the common test `move-races`): the user moves between items (`arrowUp`,
  `arrowDown`, an `enter` that splits, a `backspace` that joins) and types right after (`key`).
  The core asks to edit an item (`edit`, with its body and the cursor), and orders to focus an
  editor and holds keys as in `focus`. A key that the core does not hold goes into the field at
  its cursor (`insertKeys`). The last step (`end`) is the item, the text and the cursor that the
  field must end with.
- The part `pressed` (the common test `pressed-races`): the user presses a key that can move the
  edit and types before the view of the core comes. The shell numbers the press (`press`), and
  gives the keys to the core (`keyHeld`) until a view shows that number (`pressed`) and while
  the core holds keys. The rest is as in `move`.
- The part `reload` (the common test `reload-races`): the user edits an item without typing and
  moves its cursor (`cursor`). The file of the page changes (`does`), and the core sends the row
  with the new body and the number (`row`), with no order. The shell writes the field with the
  body, as the numbers are equal, and keeps its cursor inside the new body (`end`).

To write the file again after the core changed, run in `client/`:

```
PETA_WRITE_EXAMPLES=1 cargo test -p client-core race_examples
```

### What the race examples do not check

A race example checks one thing: what the part of the shell decides, given the events in their
order. In a native shell that part is small and only decides: `ToldBodies` for `told`, and
`FocusOrders` (stickies-win) or `KeyRelay` (outliner-android, and the Swift shells with #1565) for
`focus`. The test hands the steps to the part and reads what it answers. The web shell is the
closest to its real code: its test runs the real `AskedOps` on a textarea of jsdom. Its core is
a stand-in, though, whose `replay` always types the key: a key that the field does not take as
text, such as Enter, is never pressed there.

A race example does not check these:

- Whether the real code of the screen (the window, the view) calls the part at the right moment
  and in the right order.
- What the OS does: when a field really takes the keyboard, and when a key really arrives.
- Anything the view does later, in another turn of its queue.

So "the race examples pass" does not mean "the shell follows ADR 104". On stickies-mac, the part
decided "put the keys into the field, then answer". But the shell handed the part a `play` that
only kept the keys, so the answer went out at once, and the view put the keys in a turn later,
through the same handler that holds keys: the core held them again. Every example passed, and the app was wrong (PR #1633).

Today the screen tests of each shell cover this gap, and issue #1644 audits which rules of ADR 104
the tests of each shell really guard. Issue #1645 lists the designs that would narrow the gap.
