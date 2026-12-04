import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import examples from '@common-tests/races.json?raw';
import { outline, shell } from './test/screens';

/** A step of an example: what the user, the OS or the core does, or what the shell must do. */
type Step =
  | { by: 'user'; enter: { item: string; cursor: number } }
  | { by: 'user'; key: string }
  | { by: 'user' | 'server'; does: string }
  | { by: 'core'; focusEditor: { item: string; replayKeys: string[] } }
  | { by: 'core'; keyRelayHolding: boolean }
  | { by: 'os'; keyboardTaken: boolean }
  | { by: 'shell'; keyHeld: string }
  | { by: 'shell'; insertKeys: string[] }
  | { by: 'shell'; answer: string };

/** An example of the part `focus` of races.json (ADR 104, decisions 2 and 3). */
type Example = {
  id: string;
  start: { editing: string; items: [string, string][] };
  steps: Step[];
};

function focusExamples(): Example[] {
  return (JSON.parse(examples) as { focus: Example[] }).focus;
}

/** The lines a step writes in the log: a key that the shell inserts is a line of its own. */
function lines(step: Step): string[] {
  if ('enter' in step) {
    return [`user enter ${step.enter.item} ${step.enter.cursor}`];
  }
  if ('key' in step) {
    return [`user key ${step.key}`];
  }
  if ('does' in step) {
    return [`${step.by} ${step.does}`];
  }
  if ('focusEditor' in step) {
    const { item, replayKeys } = step.focusEditor;
    return [`core focusEditor ${item} [${replayKeys.join(' ')}]`];
  }
  if ('keyRelayHolding' in step) {
    return [`core keyRelayHolding ${step.keyRelayHolding}`];
  }
  if ('keyboardTaken' in step) {
    return [`os keyboardTaken ${step.keyboardTaken}`];
  }
  if ('keyHeld' in step) {
    return [`shell keyHeld ${step.keyHeld}`];
  }
  if ('insertKeys' in step) {
    return step.insertKeys.map(key => `shell insert ${key}`);
  }
  return [`shell answer ${step.answer}`];
}

/** The editor of the item `itemId`, with `body`, as the outline draws it. */
function editorOf(itemId: string, body = ''): HTMLTextAreaElement {
  const host = document.createElement('app-item-editor');
  const el = document.createElement('textarea');
  el.id = `item-editor-${itemId}`;
  el.value = body;
  host.append(el);
  document.body.append(host);
  return el;
}

let stopHolding = () => {};

beforeEach(() => {
  vi.useFakeTimers();
});

afterEach(() => {
  stopHolding();
  vi.useRealTimers();
  document.body.replaceChildren();
});

// コアが確かめていない状態が前後する例（ADR 104の決定5）のうち、フォーカスの部分を、Webのシェルで回す。シェルは、預かる間のキーをコアに預け、入力欄がフォーカスを取ってから、注文のキーを入れて答える。回した例は、例のファイルのすべてである。
test('the shell holds the keys in the core and answers a focus after its field took it, in every example of the core', () => {
  const ran: string[] = [];

  for (const example of focusExamples()) {
    const { wasm, asked } = shell();
    stopHolding();
    // As the app listens: in the capture phase, before the field takes the key
    const hold = (event: KeyboardEvent) => asked.holdKey(event);
    document.addEventListener('keydown', hold, true);
    stopHolding = () => document.removeEventListener('keydown', hold, true);
    document.body.replaceChildren();
    for (const [id, body] of example.start.items) {
      editorOf(id, body);
    }
    document.getElementById(`item-editor-${example.start.editing}`)?.focus();
    const log: string[] = [];
    const update = wasm.update.bind(wasm);
    wasm.update = event => {
      const changes = update(event);
      const kept = wasm.events.at(-1);
      if (kept?.kind === 'KeyHeld') {
        log.push(`shell keyHeld ${kept.value.key}`);
      }
      return changes;
    };
    const resolve = wasm.resolve.bind(wasm);
    wasm.resolve = (id, output) => {
      log.push('shell answer focusEditor');
      return resolve(id, output);
    };
    wasm.replay = key => {
      log.push(`shell insert ${key.key}`);
      return { kind: 'Type', value: key.key };
    };
    let order = 0;

    for (const step of example.steps) {
      if (step.by === 'shell') {
        continue;
      }
      log.push(...lines(step));
      if ('does' in step) {
        // Only the core hears of it: what follows comes from the core
        continue;
      }
      if ('enter' in step) {
        const el = document.getElementById(
          `item-editor-${step.enter.item}`,
        ) as HTMLTextAreaElement;
        el.setSelectionRange(step.enter.cursor, step.enter.cursor);
      } else if ('key' in step) {
        const target = document.activeElement ?? document.body;
        const event = new KeyboardEvent('keydown', {
          key: step.key,
          code: `Key${step.key.toUpperCase()}`,
          bubbles: true,
          cancelable: true,
        });
        target.dispatchEvent(event);
      } else if ('focusEditor' in step) {
        const { item, replayKeys } = step.focusEditor;
        if (document.getElementById(`item-editor-${item}`) === null) {
          editorOf(item);
        }
        order += 1;
        wasm.ask(order, {
          kind: 'FocusEditor',
          item_id: item,
          replay_keys: replayKeys.map(key => ({
            key,
            code: `Key${key.toUpperCase()}`,
            shift_key: false,
            ctrl_key: false,
            alt_key: false,
            meta_key: false,
          })),
        });
      } else if ('keyRelayHolding' in step) {
        wasm.push(
          [],
          [
            {
              kind: 'Outline',
              value: outline({ key_relay_holding: step.keyRelayHolding }),
            },
          ],
        );
      } else {
        // The OS gives the field the keyboard once the shell asked for it, after the render
        vi.runAllTimers();
      }
    }

    expect(log, example.id).toEqual(example.steps.flatMap(lines));
    ran.push(example.id);
  }

  const inFile = focusExamples().map(example => example.id);
  expect(inFile.length).toBeGreaterThan(0);
  expect(ran).toEqual(inFile);
});
