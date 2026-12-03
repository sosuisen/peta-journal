import assert from 'node:assert/strict';
import { test } from 'node:test';
import { outcomes, plan, shardsProblem, testsOf } from './shards.mjs';

const ENUMERATION = {
  errors: [],
  values: [
    {
      testPlan: 'PetaJournal',
      enabledTests: [
        { identifier: 'PetaJournalUITests/JournalScreenTests/testB()' },
        { identifier: 'PetaBorderTests/ShellTests/testA()' },
        { identifier: 'PetaJournalUITests/JournalScreenTests/testA()' },
        { identifier: 'PetaJournalTests/PadTests/testA' },
        { identifier: 'PetaBorderTests/RichTextTests/testA()' },
        { identifier: 'PetaJournalUITests/SyncScreenTests/testA()' },
        { identifier: 'PetaBorderTests/JournalTestCase' },
      ],
      disabledTests: [{ identifier: 'PetaJournalTests/PadTests/testOff()' }],
    },
  ],
};

test('the tests are the enabled ones of the enumeration, as bundle/class/method, each once, without a class that has none', () => {
  assert.deepEqual(testsOf(ENUMERATION), [
    'PetaBorderTests/RichTextTests/testA',
    'PetaBorderTests/ShellTests/testA',
    'PetaJournalTests/PadTests/testA',
    'PetaJournalUITests/JournalScreenTests/testA',
    'PetaJournalUITests/JournalScreenTests/testB',
    'PetaJournalUITests/SyncScreenTests/testA',
  ]);
});

test('an enumeration with an error or without a test is refused', () => {
  assert.throws(() => testsOf({ ...ENUMERATION, errors: ['no simulator'] }), /no simulator/);
  assert.throws(() => testsOf({ errors: [], values: [{ enabledTests: [] }] }), /no test/);
});

test('a bundle of unit tests stays whole in one shard, and the tests of the screen are dealt one by one', () => {
  const all = testsOf(ENUMERATION);
  const shards = [0, 1, 2].map((shard) => plan(all, shard, 3));
  assert.deepEqual(shards[0].only, ['PetaBorderTests', 'PetaJournalUITests/JournalScreenTests/testB']);
  assert.deepEqual(shards[1].only, ['PetaJournalTests', 'PetaJournalUITests/SyncScreenTests/testA']);
  assert.deepEqual(shards[2].only, ['PetaJournalUITests/JournalScreenTests/testA']);
  assert.deepEqual(shards[0].mine, ['PetaBorderTests/RichTextTests/testA', 'PetaBorderTests/ShellTests/testA', 'PetaJournalUITests/JournalScreenTests/testB']);
  assert.deepEqual(shards.flatMap((s) => s.mine).sort(), all);
});

test('one shard runs every test', () => {
  const all = testsOf(ENUMERATION);
  assert.deepEqual(plan(all, 0, 1).mine, all);
});

test('the log tells which tests passed, which failed, and which failed first and passed on the retry', () => {
  const log = [
    "Test Case '-[PetaBorderTests.ShellTests testA]' started.",
    "Test Case '-[PetaBorderTests.ShellTests testA]' passed (0.5 seconds).",
    "Test Case '-[PetaJournalUITests.JournalScreenTests testB]' failed (3.0 seconds).",
    "2026-12-03 PetaJournal[1:2]Test Case '-[PetaJournalUITests.JournalScreenTests testB]' passed (2.0 seconds).",
    "Test Case '-[PetaJournalUITests.JournalScreenTests testA]' failed (3.0 seconds).",
    "Test Case '-[PetaJournalUITests.JournalScreenTests testA]' failed (3.0 seconds).",
  ].join('\n');
  assert.deepEqual(outcomes(log), {
    ran: ['PetaBorderTests/ShellTests/testA', 'PetaJournalUITests/JournalScreenTests/testA', 'PetaJournalUITests/JournalScreenTests/testB'],
    passed: ['PetaBorderTests/ShellTests/testA', 'PetaJournalUITests/JournalScreenTests/testB'],
    flaky: ['PetaJournalUITests/JournalScreenTests/testB'],
  });
});

const shard = (index, mine, passed = mine) => ({ shard: index, shards: 2, all: ['a', 'b', 'c'], mine, passed, flaky: [] });

test('the shards pass when together they ran and passed each test once', () => {
  assert.equal(shardsProblem([shard(1, ['c']), shard(0, ['a', 'b'])]), undefined);
});

test('the shards fail when a test ran twice, in none, did not pass, or a shard is missing or found other tests', () => {
  assert.equal(shardsProblem([]), 'no shard ran');
  assert.match(shardsProblem([shard(0, ['a', 'b', 'c'])]), /the shards 0 ran/);
  assert.match(shardsProblem([shard(0, ['a', 'b']), shard(1, ['b', 'c'])]), /b ran in two shards/);
  assert.match(shardsProblem([shard(0, ['a']), shard(1, ['c'])]), /b ran in no shard/);
  assert.match(shardsProblem([shard(0, ['a', 'b'], ['a']), shard(1, ['c'])]), /in the shard 0, b did not pass/);
  assert.match(shardsProblem([shard(0, ['a', 'b']), { ...shard(1, ['c']), all: ['a', 'c'] }]), /the shard 1 found other tests/);
  assert.match(shardsProblem([{ ...shard(0, []), all: [] }, { ...shard(1, []), all: [] }]), /found no test/);
});
