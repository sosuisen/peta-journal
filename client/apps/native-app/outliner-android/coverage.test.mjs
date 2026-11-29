// The parts of coverage.mjs that need no device: how it reads the output of the test runner, and how
// it checks that the shards ran each test once. Run with `node --test coverage.test.mjs`.

import assert from 'node:assert/strict';
import { test } from 'node:test';
import { instrumentation, shardsProblem } from './coverage.mjs';

/** The lines that `am instrument -r` prints for one test, which ends with `code`. */
const ran = (className, name, code, { numtests = 2, stack } = {}) =>
  [
    `INSTRUMENTATION_STATUS: class=${className}`,
    'INSTRUMENTATION_STATUS: current=1',
    'INSTRUMENTATION_STATUS: id=AndroidJUnitRunner',
    `INSTRUMENTATION_STATUS: numtests=${numtests}`,
    'INSTRUMENTATION_STATUS: stream=',
    `INSTRUMENTATION_STATUS: test=${name}`,
    'INSTRUMENTATION_STATUS_CODE: 1',
    `INSTRUMENTATION_STATUS: class=${className}`,
    `INSTRUMENTATION_STATUS: numtests=${numtests}`,
    ...(stack ? [`INSTRUMENTATION_STATUS: stack=${stack}`] : []),
    'INSTRUMENTATION_STATUS: stream=.',
    `INSTRUMENTATION_STATUS: test=${name}`,
    `INSTRUMENTATION_STATUS_CODE: ${code}`,
  ].join('\r\n');

const ended = (summary) => ['INSTRUMENTATION_RESULT: stream=', '', 'Time: 1.2', '', summary, '', 'INSTRUMENTATION_CODE: -1'].join('\r\n');

// 通った回は、どのテストも通り、欠けがない。
test('a run where each test passed is whole and has no failure', () => {
  const run = instrumentation([ran('a.FooTest', 'one', 0), ran('a.FooTest', 'two', 0), ended('OK (2 tests)')].join('\r\n'));
  assert.deepEqual([...run.tests.keys()], ['a.FooTest#one', 'a.FooTest#two']);
  assert.deepEqual(run.failed(), []);
  assert.equal(run.broken(), undefined);
});

// 落ちたテストと、そのスタックの全部の行を読む。
test('a failure and an error are failed tests, with the whole stack', () => {
  const stack = 'java.lang.AssertionError: no\n\tat a.FooTest.one(FooTest.kt:3)';
  const run = instrumentation(
    [ran('a.FooTest', 'one', -2, { stack }), ran('a.FooTest', 'two', -1), ended('FAILURES!!!\nTests run: 2,  Failures: 2')].join('\r\n'),
  );
  assert.deepEqual(run.failed(), ['a.FooTest#one', 'a.FooTest#two']);
  assert.equal(run.tests.get('a.FooTest#one').stack, stack);
  assert.equal(run.broken(), undefined);
});

// 無視したテストと、前提が成り立たなかったテストは、落ちていない。
test('an ignored test and a test whose assumption failed are not failed', () => {
  const run = instrumentation([ran('a.FooTest', 'one', -3), ran('a.FooTest', 'two', -4), ended('OK (2 tests)')].join('\n'));
  assert.deepEqual(run.failed(), []);
  assert.deepEqual(
    [...run.tests.values()].map((t) => t.status),
    ['ignored', 'skipped'],
  );
});

// アプリが落ちて途中で終わった回は、欠けている。始まって終わらなかったテストも、走らなかったテストも見逃さない。
test('a run that the crash of the app ended early is not whole', () => {
  const start = ran('a.FooTest', 'one', 0).split('\r\n').slice(0, 7).join('\n');
  const crashed = instrumentation([start, 'INSTRUMENTATION_RESULT: shortMsg=Process crashed.', 'INSTRUMENTATION_CODE: 0'].join('\n'));
  assert.match(crashed.broken(), /Process crashed/);
  const unended = instrumentation([start, ended('OK (1 test)')].join('\n'));
  assert.match(unended.broken(), /did not end: a\.FooTest#one/);
  const short = instrumentation([ran('a.FooTest', 'one', 0, { numtests: 3 }), ended('OK (1 test)')].join('\n'));
  assert.equal(short.broken(), '1 of 3 tests ran');
  const silent = instrumentation(ran('a.FooTest', 'one', 0, { numtests: 1 }));
  assert.ok(silent.broken());
});

const shard = (index, count, mine, all = ['A', 'B', 'C', 'D']) => ({ shard: index, shards: count, all, mine, passed: mine, flaky: [] });

// シャードは、どのテストも1回ずつ回したときだけ、そろっている。
test('the shards ran each test once', () => {
  assert.equal(shardsProblem([shard(0, 2, ['A', 'C']), shard(1, 2, ['B', 'D'])]), undefined);
  assert.equal(shardsProblem([shard(0, 1, ['A', 'B', 'C', 'D'])]), undefined);
});

// シャードが欠けたり、テストが2つのシャードで回ったり、どのシャードでも回らなかったり、通らなかったりすれば、そろっていない。
test('a shard left out, a test run twice or never, or a test that did not pass is a problem', () => {
  assert.equal(shardsProblem([]), 'no shard ran');
  assert.match(shardsProblem([shard(0, 2, ['A', 'B', 'C', 'D'])]), /the shards 0 ran/);
  assert.match(shardsProblem([shard(0, 2, ['A', 'B']), shard(0, 2, ['C', 'D'])]), /the shards 0, 0 ran/);
  assert.equal(shardsProblem([shard(0, 2, ['A', 'B']), shard(1, 2, ['B', 'C', 'D'])]), 'B ran in two shards');
  assert.equal(shardsProblem([shard(0, 2, ['A']), shard(1, 2, ['B', 'D'])]), 'C ran in no shard');
  assert.match(shardsProblem([shard(0, 2, ['A', 'C']), shard(1, 2, ['B', 'D'], ['A', 'B', 'C'])]), /shard 1 found other tests/);
  assert.equal(shardsProblem([shard(0, 1, [], [])]), 'the shards found no test');
  const failed = { ...shard(0, 1, ['A', 'B', 'C', 'D']), passed: ['A', 'B', 'C'] };
  assert.equal(shardsProblem([failed]), 'in the shard 0, D did not pass');
});
