import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import { AskedOps, deferredKey } from './asked';
import type { DeferredKey, PageScroll } from './border/peta-types';
import { outline, shell } from './test/screens';

beforeEach(() => {
  vi.useFakeTimers();
});

afterEach(() => {
  vi.useRealTimers();
  document.body.replaceChildren();
});

/** The editor of the item `itemId` on the page, with `text` and the cursor at its end. */
function editorOf(itemId: string, text = ''): HTMLTextAreaElement {
  const host = document.createElement('app-item-editor');
  const el = document.createElement('textarea');
  // jsdom lays nothing out: the text of the editor is 10px high for each letter
  Object.defineProperty(el, 'scrollHeight', {
    get: () => el.value.length * 10,
  });
  el.id = `item-editor-${itemId}`;
  el.value = text;
  el.setSelectionRange(text.length, text.length);
  host.append(el);
  document.body.append(host);
  return el;
}

function held(key: string, changes: Partial<DeferredKey> = {}): DeferredKey {
  return {
    key,
    code: key,
    shift_key: false,
    ctrl_key: false,
    alt_key: false,
    meta_key: false,
    ...changes,
  };
}

// 編集欄へのフォーカス
describe('the focus of an editor', () => {
  // 描いたあとに項目の編集欄へフォーカスし、番号でDoneと答える。
  test('the editor of the item gets the focus after the render, and Done answers its number', () => {
    const { wasm } = shell();
    const el = editorOf('a', 'one');

    wasm.ask(4, { kind: 'FocusEditor', item_id: 'a', replay_keys: [] });
    const before = document.activeElement;
    vi.runAllTimers();

    expect(before).not.toBe(el);
    expect(document.activeElement).toBe(el);
    expect(el.style.height).toBe('30px');
    expect(wasm.answers).toEqual([{ id: 4, output: { kind: 'Done' } }]);
  });

  // 項目の名前がなければ、画面の編集欄へフォーカスする。
  test('without an item the editor on the screen gets the focus', () => {
    const { wasm } = shell();
    const el = editorOf('b');

    wasm.ask(1, { kind: 'FocusEditor', item_id: null, replay_keys: [] });
    vi.runAllTimers();

    expect(document.activeElement).toBe(el);
    expect(wasm.answers).toEqual([{ id: 1, output: { kind: 'Done' } }]);
  });

  // 編集欄が画面になくても、Doneと答える。コアが待ち続けないためである。
  test('Done answers even when the editor is not on the screen', () => {
    const { wasm } = shell();

    wasm.ask(2, { kind: 'FocusEditor', item_id: 'a', replay_keys: [] });
    vi.runAllTimers();

    expect(wasm.answers).toEqual([{ id: 2, output: { kind: 'Done' } }]);
  });
});

// 預けたキーの再生
describe('the replay of the held keys', () => {
  // 文字のキーは選択範囲に打ち、消すキーは範囲を消し、動かすキーはカーソルを動かす。変わった本文は、コアに渡る。
  test('a letter types, a delete deletes and a move moves, and the changed text goes to the core', () => {
    const { wasm } = shell();
    const el = editorOf('a', 'xy');
    const answers = [
      { kind: 'MoveTo' as const, value: 1n },
      { kind: 'Type' as const, value: 'ab' },
      { kind: 'Delete' as const, from: 0n, to: 1n },
    ];
    wasm.replay = () => answers.shift() ?? { kind: 'Press' };

    wasm.ask(1, {
      kind: 'FocusEditor',
      item_id: 'a',
      replay_keys: [held('Home'), held('a'), held('Backspace')],
    });
    vi.runAllTimers();

    expect(el.value).toBe('aby');
    expect(el.style.height).toBe('30px');
    expect(wasm.replays.map(r => [r.text, r.start, r.end])).toEqual([
      ['xy', 2, 2],
      ['xy', 1, 1],
      ['xaby', 3, 3],
    ]);
    expect(wasm.typings).toEqual([
      { kind: 'Changed', item_id: 'a', body: 'xaby', told: 0n },
      { kind: 'Changed', item_id: 'a', body: 'aby', told: 0n },
    ]);
    expect(el.selectionStart).toBe(0);
  });

  // 文字を打ったあとは、ウィキリンクを探すための文とカーソルをコアに渡す。
  test('after a replayed letter the core is given the text and the cursor for the wiki link', () => {
    const { wasm } = shell();
    editorOf('a');
    wasm.replay = () => ({ kind: 'Type', value: 'x' });

    wasm.ask(1, {
      kind: 'FocusEditor',
      item_id: 'a',
      replay_keys: [held('x')],
    });
    vi.runAllTimers();

    expect(wasm.events).toEqual([
      {
        kind: 'WikiQuery',
        item_id: 'a',
        context: { kind: 'Editor', text: 'x', cursor: 1n },
      },
    ]);
  });

  // ほかのキーは、修飾キーとともに、編集欄に押される。
  test('any other key is pressed in the editor, with its modifiers', () => {
    const { wasm } = shell();
    const el = editorOf('a');
    const pressed: KeyboardEvent[] = [];
    el.addEventListener('keydown', event => pressed.push(event));

    wasm.ask(1, {
      kind: 'FocusEditor',
      item_id: 'a',
      replay_keys: [held('Tab', { shift_key: true, alt_key: true })],
    });
    vi.runAllTimers();

    expect(pressed.map(deferredKey)).toEqual([
      held('Tab', { shift_key: true, alt_key: true }),
    ]);
    expect([pressed[0]?.bubbles, pressed[0]?.cancelable]).toEqual([true, true]);
  });

  // コアは、注文に答えるまでキーを預かり続ける（ADR 087）。答えてから再生するので、キーは編集欄に入る。
  test('the keys play into the editor though the core holds keys until the answer', () => {
    const { wasm } = shell();
    const el = editorOf('a');
    wasm.push(
      [],
      [{ kind: 'Outline', value: outline({ key_relay_holding: true }) }],
    );
    wasm.answerNext(
      [],
      [{ kind: 'Outline', value: outline({ key_relay_holding: false }) }],
    );
    wasm.replay = () => ({ kind: 'Type', value: 'b' });

    wasm.ask(1, {
      kind: 'FocusEditor',
      item_id: 'a',
      replay_keys: [held('b')],
    });
    vi.runAllTimers();

    expect(el.value).toBe('b');
    expect(wasm.events.filter(e => e.kind === 'KeyHeld')).toEqual([]);
    expect(wasm.answers).toEqual([{ id: 1, output: { kind: 'Done' } }]);
  });

  // 答えたあとも、コアがあとの注文のためにキーを預かっていれば、預けたキーはこの編集欄に入る。あとの移動より前に押したキーだからである。
  test('the keys play into the editor while the core still holds keys for a later order', () => {
    const { wasm } = shell();
    const el = editorOf('a');
    wasm.push(
      [],
      [{ kind: 'Outline', value: outline({ key_relay_holding: true }) }],
    );
    wasm.replay = () => ({ kind: 'Type', value: 'b' });

    wasm.ask(1, {
      kind: 'FocusEditor',
      item_id: 'a',
      replay_keys: [held('b')],
    });
    vi.runAllTimers();

    expect(el.value).toBe('b');
    expect(wasm.events.filter(e => e.kind === 'KeyHeld')).toEqual([]);
  });

  // 注文のキーをすべて入れてから答える。押すキーはコアに渡り、Enterのように編集を別の欄へ移し始めることがある。答えのときにコアがそれを知っていれば、答えまでに預かったキーをどの欄へ渡すかを決められる。
  test('the answer comes after the keys, a pressed key too', () => {
    const { wasm } = shell();
    const el = editorOf('a');
    wasm.replay = key =>
      key.key === 'Enter'
        ? { kind: 'Press' }
        : { kind: 'Type', value: key.key };
    const answeredAtPress: number[] = [];
    el.addEventListener('keydown', () =>
      answeredAtPress.push(wasm.answers.length),
    );

    wasm.ask(1, {
      kind: 'FocusEditor',
      item_id: 'a',
      replay_keys: [held('b'), held('Enter')],
    });
    vi.runAllTimers();

    expect(el.value).toBe('b');
    expect(answeredAtPress).toEqual([0]);
    expect(wasm.answers).toEqual([{ id: 1, output: { kind: 'Done' } }]);
  });

  // 編集欄が本当にフォーカスを取るまでは答えない。フォーカスのイベントで、キーを入れて答える（ADR 104の決定2）。
  test('the answer waits for the focus event of the field', () => {
    const { wasm } = shell();
    const el = editorOf('a');
    vi.spyOn(el, 'focus').mockImplementation(() => {});
    wasm.replay = () => ({ kind: 'Type', value: 'x' });

    wasm.ask(1, {
      kind: 'FocusEditor',
      item_id: 'a',
      replay_keys: [held('x')],
    });
    vi.runAllTimers();
    const before = [el.value, wasm.answers.length];
    el.dispatchEvent(new FocusEvent('focus'));
    el.dispatchEvent(new FocusEvent('focus'));

    expect(before).toEqual(['', 0]);
    expect(el.value).toBe('x');
    expect(wasm.answers).toEqual([{ id: 1, output: { kind: 'Done' } }]);
  });

  // もうフォーカスを持つ編集欄にはフォーカスのイベントが来ないので、すぐ答える。
  test('a field that has the keyboard already is answered at once', () => {
    const { wasm } = shell();
    const el = editorOf('a');
    el.focus();
    const focus = vi.spyOn(el, 'focus');

    wasm.ask(1, { kind: 'FocusEditor', item_id: 'a', replay_keys: [] });
    vi.runAllTimers();

    expect(focus).not.toHaveBeenCalled();
    expect(wasm.answers).toEqual([{ id: 1, output: { kind: 'Done' } }]);
  });
});

// コアがキーを預かる間のキー
describe('a key while the core holds keys', () => {
  /** A shell whose core holds keys, and a key pressed on `target`. */
  function holding(holds = true) {
    const drawn = shell();
    drawn.wasm.push(
      [],
      [{ kind: 'Outline', value: outline({ key_relay_holding: holds }) }],
    );
    const press = (
      init: KeyboardEventInit,
      target: Element = document.body,
    ) => {
      const event = new KeyboardEvent('keydown', {
        key: 'y',
        code: 'KeyY',
        bubbles: true,
        cancelable: true,
        ...init,
      });
      let held = false;
      target.addEventListener(
        'keydown',
        () => (held = drawn.asked.holdKey(event)),
        { once: true },
      );
      target.dispatchEvent(event);
      return { held, prevented: event.defaultPrevented };
    };
    return { ...drawn, press };
  }

  // どこで押したキーも、コアに預け、ほかには渡さない。
  test('goes to the core wherever it is pressed, and nowhere else', () => {
    const { wasm, press } = holding();
    const el = editorOf('a');

    const results = [press({}), press({ key: 'z', code: 'KeyZ' }, el)];

    expect(results).toEqual([
      { held: true, prevented: true },
      { held: true, prevented: true },
    ]);
    expect(wasm.events).toEqual([
      { kind: 'KeyHeld', value: held('y', { code: 'KeyY' }) },
      { kind: 'KeyHeld', value: held('z', { code: 'KeyZ' }) },
    ]);
  });

  // Ctrl、Command、IMEのキーと、項目の編集欄でもページでもない所のキーは預けない。確認のボタンのEnterは、ボタンのものである。
  test('is not held with Ctrl, Command or the IME, nor off the editors', () => {
    const { wasm, press } = holding();
    const input = document.createElement('input');
    const button = document.createElement('button');
    const other = document.createElement('textarea');
    document.body.append(input, button, other);

    const results = [
      press({ ctrlKey: true }),
      press({ metaKey: true }),
      press({ isComposing: true }),
      press({}, input),
      press({ key: 'Enter' }, button),
      press({}, other),
    ].map(result => result.held);

    expect(results).toEqual([false, false, false, false, false, false]);
    expect(wasm.events).toEqual([]);
  });

  // コアが預かっていなければ、預けない。
  test('is not held when the core does not hold keys', () => {
    const { wasm, press } = holding(false);

    expect(press({}).held).toBe(false);
    expect(wasm.events).toEqual([]);
  });

  // シェルが再生して押すキーは、コアが預かっていても預けない。預けると、何度でもコアに戻るためである。
  test('is not held when the shell plays it', () => {
    const { wasm, asked } = holding();
    const el = editorOf('a');
    const hold = (event: KeyboardEvent) => asked.holdKey(event);
    document.addEventListener('keydown', hold, true);
    const pressed: string[] = [];
    el.addEventListener('keydown', event => pressed.push(event.key));

    wasm.ask(1, {
      kind: 'FocusEditor',
      item_id: 'a',
      replay_keys: [held('Tab')],
    });
    vi.runAllTimers();
    document.removeEventListener('keydown', hold, true);

    expect(pressed).toEqual(['Tab']);
    expect(wasm.events).toEqual([]);
  });
});

// 項目までのスクロール
describe('the scroll to an item', () => {
  // スクロールは知らせなので、アウトラインに渡すだけで、答えない。
  test('the outline scrolls, and no answer goes back', () => {
    const { wasm, asked } = shell();
    const scrolled: [string, boolean][] = [];
    asked.scroller = (itemId, smooth) => scrolled.push([itemId, smooth]);

    wasm.ask(1, { kind: 'ScrollToItem', item_id: 'a', smooth: true });

    expect(scrolled).toEqual([['a', true]]);
    expect(wasm.answers).toEqual([]);
  });
});

// ページのスクロール
describe('the scroll of the page', () => {
  // スクロールは知らせなので、アウトラインに渡すだけで、答えない。
  test('the outline scrolls, and no answer goes back', () => {
    const { wasm, asked } = shell();
    const scrolled: PageScroll[] = [];
    asked.pager = scroll => scrolled.push(scroll);

    wasm.ask(1, { kind: 'ScrollPage', value: { kind: 'HalfDown' } });

    expect(scrolled).toEqual([{ kind: 'HalfDown' }]);
    expect(wasm.answers).toEqual([]);
  });
});

// 項目を見せるスクロール
describe('the scroll that shows an item', () => {
  // 知らせなので、アウトラインに項目を渡すだけで、答えない（#1838）。
  test('the outline is given the item, and no answer goes back', () => {
    const { wasm, asked } = shell();
    const revealed: string[] = [];
    asked.revealer = itemId => revealed.push(itemId);

    wasm.ask(1, { kind: 'RevealItem', item_id: 'b' });

    expect(revealed).toEqual(['b']);
    expect(wasm.answers).toEqual([]);
  });
});

// 破壊的な確認
describe('the confirm of a deletion', () => {
  // 確認が来るとメッセージが出て、答えるとその番号にはいかいいえが返り、メッセージは消える。
  test('the message shows, and the answer goes back by its number', () => {
    const { wasm, asked } = shell();
    let told = 0;
    asked.subscribe(() => (told += 1));

    wasm.ask(5, { kind: 'ConfirmDestructive', value: 'Delete 2 items?' });
    const shown = asked.confirmMessage();
    asked.answerConfirm(false);

    expect(shown).toBe('Delete 2 items?');
    expect(asked.confirmMessage()).toBeNull();
    expect(wasm.answers).toEqual([
      { id: 5, output: { kind: 'Bool', value: false } },
    ]);
    expect(told).toBe(2);
  });

  // 待っている確認がなければ、答えは何もしない。
  test('an answer without a confirm does nothing', () => {
    const { wasm, asked } = shell();
    let told = 0;
    asked.subscribe(() => (told += 1));

    asked.answerConfirm(true);

    expect(wasm.answers).toEqual([]);
    expect(told).toBe(0);
  });

  // 読むのをやめた部品には、もう知らせない。
  test('a reader that stopped reading is not told', () => {
    const { wasm, asked } = shell();
    let told = 0;
    const stop = asked.subscribe(() => (told += 1));

    stop();
    wasm.ask(5, { kind: 'ConfirmDestructive', value: 'Delete?' });

    expect(told).toBe(0);
  });
});

// 答えの行き先
describe('where the answers go', () => {
  // コアを渡す前に答えると、エラーになる。
  test('an answer before the core is given is an error', () => {
    const asked = new AskedOps();
    asked.take({ id: 1, op: { kind: 'ConfirmDestructive', value: 'Delete?' } });

    expect(() => asked.answerConfirm(true)).toThrow(Error);
  });
});

// シェルがしない操作
describe('an operation the shell does not do', () => {
  // Webのシェルがしない操作は、エラーとして書き残す。
  test('is written down as an error', () => {
    const { wasm } = shell();
    const error = vi.spyOn(console, 'error').mockImplementation(() => {});

    wasm.ask(1, { kind: 'SetTitle', value: 'notes' });

    expect(error).toHaveBeenCalledOnce();
    error.mockRestore();
  });
});
