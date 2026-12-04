import assert from 'node:assert/strict';
import { test } from 'node:test';
import { outcomes, plan, shardsProblem, testsOf } from './shards.mjs';

const SYMBOLS = [
  '@objc PetaJournalUITests.JournalScreenTests.testB() -> ()',
  'PetaJournalUITests.JournalScreenTests.testB() -> ()',
  '@objc PetaBorderTests.ShellTests.testA() -> ()',
  '@objc PetaJournalUITests.JournalScreenTests.testA() -> ()',
  '@objc PetaJournalTests.PadTests.testA() throws -> ()',
  '@objc PetaBorderTests.RichTextTests.testA() -> ()',
  '@objc PetaJournalUITests.SyncScreenTests.testA() -> ()',
  '@objc PetaBorderTests.ShellTests.testWith(_: Swift.Int) -> ()',
  '@objc PetaBorderTests.ShellTests.setUp() -> ()',
  '@objc PetaBorderTests.ShellTests.testA() -> ()',
].join('\n');

const ALL = [
  'PetaBorderTests/RichTextTests/testA',
  'PetaBorderTests/ShellTests/testA',
  'PetaJournalTests/PadTests/testA',
  'PetaJournalUITests/JournalScreenTests/testA',
  'PetaJournalUITests/JournalScreenTests/testB',
  'PetaJournalUITests/SyncScreenTests/testA',
];

test('the tests are the methods test…() that the bundles give to objective-c, as bundle/class/method, each once', () => {
  assert.deepEqual(testsOf(SYMBOLS), ALL);
  assert.throws(() => testsOf('PetaBorderTests.ShellTests.helper() -> ()'), /no test/);
});

test('the shards are balanced by the time of each test, a bundle of unit tests counting with its start', () => {
  const times = {
    'PetaBorderTests/RichTextTests/testA': 5,
    'PetaBorderTests/ShellTests/testA': 5,
    'PetaJournalUITests/JournalScreenTests/testA': 60,
    'PetaJournalUITests/JournalScreenTests/testB': 30,
  };
  // PetaBorderTests weighs 5 + 5 + 40, PetaJournalTests the default 20 + 40, SyncScreenTests/testA the default 20
  const shards = [0, 1, 2].map((shard) => plan(ALL, shard, 3, times));
  assert.deepEqual(shards[0].mine, ['PetaJournalTests/PadTests/testA', 'PetaJournalUITests/SyncScreenTests/testA']);
  assert.deepEqual(shards[1].mine, ['PetaJournalUITests/JournalScreenTests/testA']);
  assert.deepEqual(shards[2].mine, ['PetaBorderTests/RichTextTests/testA', 'PetaBorderTests/ShellTests/testA', 'PetaJournalUITests/JournalScreenTests/testB']);
  assert.deepEqual(shards.flatMap((s) => s.mine).sort(), ALL);
  assert.deepEqual(shards[0].args, ['-only-testing:PetaJournalTests', '-only-testing:PetaJournalUITests/SyncScreenTests/testA']);
  assert.deepEqual(shards[1].args, ['-only-testing:PetaJournalUITests/JournalScreenTests/testA']);
});

test('the last shard runs what the others do not, so that no test that the list missed is left out', () => {
  const shards = [0, 1, 2].map((shard) => plan(ALL, shard, 3, {}));
  const others = shards.slice(0, 2).flatMap((s) => s.args.map((a) => a.replace('-only-testing:', '-skip-testing:')));
  assert.deepEqual([...shards[2].args].sort(), others.sort());
  assert.ok(shards[2].args.every((a) => a.startsWith('-skip-testing:')));
});

test('one shard runs every test, and skips nothing', () => {
  assert.deepEqual(plan(ALL, 0, 1, {}), { mine: ALL, args: [] });
});

// The shape of `xcrun xcresulttool get test-results tests`: a test that failed and passed on the
// retry has a repetition for each try. The log of xcodebuild does not tell this well: the app
// writes into the same output, and once split the line of a result of a test (#1583)
const RESULTS = {
  testNodes: [
    {
      nodeType: 'Test Plan',
      name: 'PetaJournal',
      children: [
        {
          nodeType: 'Unit test bundle',
          name: 'PetaBorderTests',
          children: [
            { nodeType: 'Test Suite', name: 'ShellTests', children: [{ nodeType: 'Test Case', name: 'testA()', result: 'Passed' }] },
          ],
        },
        {
          nodeType: 'UI test bundle',
          name: 'PetaJournalUITests',
          children: [
            {
              nodeType: 'Test Suite',
              name: 'JournalScreenTests',
              children: [
                {
                  nodeType: 'Test Case',
                  name: 'testB()',
                  result: 'Passed',
                  children: [
                    { nodeType: 'Repetition', name: 'First Run', result: 'Failed' },
                    { nodeType: 'Repetition', name: 'Retry 1', result: 'Passed' },
                  ],
                },
                {
                  nodeType: 'Test Case',
                  name: 'testA()',
                  result: 'Failed',
                  children: [
                    { nodeType: 'Repetition', name: 'First Run', result: 'Failed' },
                    { nodeType: 'Repetition', name: 'Retry 1', result: 'Failed' },
                  ],
                },
                { nodeType: 'Test Case', name: 'testC()', result: 'Skipped' },
              ],
            },
          ],
        },
      ],
    },
  ],
};

test('the result bundle tells which tests passed, which failed, and which failed first and passed on the retry', () => {
  assert.deepEqual(outcomes(RESULTS), {
    ran: ['PetaBorderTests/ShellTests/testA', 'PetaJournalUITests/JournalScreenTests/testA', 'PetaJournalUITests/JournalScreenTests/testB'],
    passed: ['PetaBorderTests/ShellTests/testA', 'PetaJournalUITests/JournalScreenTests/testB'],
    flaky: ['PetaJournalUITests/JournalScreenTests/testB'],
  });
});

test('a shard that ran no test has no results', () => {
  assert.deepEqual(outcomes({ testNodes: [] }), { ran: [], passed: [], flaky: [] });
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
