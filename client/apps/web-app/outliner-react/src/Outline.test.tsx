import { act, fireEvent } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest';
import type { Row } from './border/peta-types';
import Outline from './Outline';
import { draw, focusAt, outline, row, shell } from './test/screens';

// jsdom lays nothing out: the list is 600px high with 3000px of content. The header and each
// row are 28px, the height the outline gives a row it has not measured yet
const HEIGHTS = ['offsetHeight', 'clientHeight', 'scrollHeight'] as const;
const kept = HEIGHTS.map(name =>
  Object.getOwnPropertyDescriptor(HTMLElement.prototype, name),
);
const heightOf = (element: Element) =>
  element.classList.contains('outline-viewport') ? 600 : 28;
beforeEach(() => {
  for (const name of HEIGHTS) {
    Object.defineProperty(HTMLElement.prototype, name, {
      configurable: true,
      get(this: HTMLElement) {
        return name === 'scrollHeight' && heightOf(this) === 600
          ? 3000
          : heightOf(this);
      },
    });
  }
  vi.spyOn(Element.prototype, 'getBoundingClientRect').mockImplementation(
    function (this: Element) {
      return new DOMRect(0, 0, 800, heightOf(this));
    },
  );
});
afterEach(() => {
  HEIGHTS.forEach((name, i) => {
    const descriptor = kept[i];
    if (descriptor !== undefined) {
      Object.defineProperty(HTMLElement.prototype, name, descriptor);
    }
  });
  vi.restoreAllMocks();
});

/** Draws the outline of `rows`, with `selecting` items selected. */
function drawn(rows: Row[], selecting = false) {
  const ui = shell();
  ui.wasm.push(
    [{ kind: 'Reset', items: rows }],
    [{ kind: 'Outline', value: outline({ selection_mode: selecting }) }],
  );
  const view = draw(
    ui,
    <Outline header={<h2>title</h2>} footer={<p>links</p>} />,
  );
  const list = view.container.querySelector(
    'cdk-virtual-scroll-viewport',
  ) as HTMLElement;
  return { ...ui, ...view, list };
}

function shown(container: HTMLElement): string[] {
  return [...container.querySelectorAll<HTMLElement>('.outline-row')].map(
    r => r.dataset.rowId ?? '',
  );
}

// アウトライン
describe('the outline', () => {
  // 行は、コアの順に、見出しと足元の間に並ぶ。日付の見出しのある行は、それを出す。
  test('the rows come in the order of the core, between the header and the footer, with their date headers', () => {
    const { container } = drawn([
      row('a', 'one', { date_header: '2026-11-23' }),
      row('b', 'two'),
    ]);

    expect(shown(container)).toEqual(['a', 'b']);
    expect(
      [...container.querySelectorAll('.date-header')].map(h => h.textContent),
    ).toEqual(['2026-11-23']);
    const parts = [
      ...(container.querySelector('cdk-virtual-scroll-viewport')?.children ??
        []),
    ].map(e => e.className);
    expect(parts).toEqual([
      'outline-header',
      'cdk-virtual-scroll-content-wrapper',
      'outline-footer',
    ]);
  });

  // 見出しと足元を渡さなければ、その箱もない。
  test('without a header and a footer there are no boxes for them', () => {
    const { container } = draw(shell(), <Outline />);

    expect(container.querySelector('.outline-header')).toBeNull();
    expect(container.querySelector('.outline-footer')).toBeNull();
  });

  // コアが行を変えると、出す行も変わる。
  test('the rows follow the changes of the core', () => {
    const { container, wasm } = drawn([row('a'), row('b')]);

    act(() =>
      wasm.push([
        { kind: 'Remove', at: 0 },
        { kind: 'Insert', at: 1, item: row('c') },
      ]),
    );

    expect(shown(container)).toEqual(['b', 'c']);
  });

  // 編集中の行だけが、フォーカスの頼みを受け取る。
  test('only the row in edit gets the focus request', () => {
    const { wasm } = drawn([row('a'), row('b', 'two', { is_editing: true })]);
    act(() =>
      wasm.push(
        [],
        [
          {
            kind: 'Outline',
            value: outline({ focus_request: focusAt(1, 'b', 0) }),
          },
        ],
      ),
    );

    expect(document.activeElement).toBe(
      document.getElementById('item-editor-b'),
    );
  });

  // Shiftを押したホイールは、行の拡大と縮小をコアに頼む。上に回すと拡大である。
  test('the wheel with Shift asks the core to zoom the row, in when turned up', () => {
    const { container, wasm } = drawn([row('a')]);
    const a = container.querySelector('.outline-row') as Element;

    fireEvent.wheel(a, { deltaY: -1, shiftKey: true });
    fireEvent.wheel(a, { deltaY: 1, shiftKey: true });
    fireEvent.wheel(a, { deltaY: 1 });

    expect(wasm.events).toEqual([
      { kind: 'ZoomStep', item_id: 'a', up: true },
      { kind: 'ZoomStep', item_id: 'a', up: false },
    ]);
  });

  // 動かすと、上から動いたかと、見える行と描いた行の範囲をコアに知らせる。
  test('a scroll tells the core whether it left the top, and which rows are seen and drawn', () => {
    const { list, wasm } = drawn([row('a'), row('b'), row('c')]);

    list.scrollTop = 0;
    fireEvent.scroll(list);
    // The header is 28px high, so the second row is at the top from 56px down
    list.scrollTop = 56;
    fireEvent.scroll(list);

    expect(wasm.events).toEqual([
      {
        kind: 'OutlineScrolled',
        scrolled_from_top: false,
        top_visible_index: 0n,
        rendered_start: 0n,
        rendered_end: 3n,
      },
      {
        kind: 'OutlineScrolled',
        scrolled_from_top: true,
        top_visible_index: 1n,
        rendered_start: 0n,
        rendered_end: 3n,
      },
    ]);
  });

  // 行がなければ、見える行も描いた行もない。
  test('without rows no row is seen or drawn', () => {
    const { list, wasm } = drawn([]);

    fireEvent.scroll(list);

    expect(wasm.events).toEqual([
      {
        kind: 'OutlineScrolled',
        scrolled_from_top: false,
        top_visible_index: 0n,
        rendered_start: 0n,
        rendered_end: 0n,
      },
    ]);
  });

  // 描くのは画面の近くの行だけで、上下の余白が残りの行の高さになる。下には、一覧の高さの半分の空きがある。
  test('only the rows near the screen are drawn, and the padding stands for the rest', () => {
    const rows = Array.from({ length: 100 }, (_, i) => row(`r${i}`));
    const { container, list } = drawn(rows);
    const wrapper = container.querySelector(
      '.cdk-virtual-scroll-content-wrapper',
    ) as HTMLElement;
    const heights = () => ({
      top: parseFloat(wrapper.style.paddingTop),
      drawn: shown(container).length * 28,
      bottom: parseFloat(wrapper.style.paddingBottom),
    });
    const atTop = heights();

    list.scrollTop = 1500;
    fireEvent.scroll(list);
    const below = heights();

    expect(atTop.top).toBe(0);
    expect(below.top).toBeGreaterThan(0);
    expect(shown(container)).not.toContain('r0');
    for (const { top, drawn, bottom } of [atTop, below]) {
      expect(drawn).toBeLessThan(100 * 28);
      expect(top + drawn + bottom).toBe(100 * 28 + 300);
    }
  });

  // 編集中の行は、一覧がそこから離れてスクロールしても、元の位置に描かれたまま残る。編集欄が消えると、打った文字の行き先がなくなるためである（#1836）。
  test('the edited row stays drawn at its place while the list scrolls away below it', () => {
    const rows = Array.from({ length: 100 }, (_, i) =>
      row(`r${i}`, '', { is_editing: i === 0 }),
    );
    const { container, list } = drawn(rows);
    const wrapper = container.querySelector(
      '.cdk-virtual-scroll-content-wrapper',
    ) as HTMLElement;

    list.scrollTop = 1500;
    fireEvent.scroll(list);

    const kept = container.querySelector<HTMLElement>('[data-row-id="r0"]');
    expect(kept?.querySelector('textarea')).not.toBeNull();
    expect([kept?.style.position, kept?.style.top]).toEqual([
      'absolute',
      '0px',
    ]);
    expect(shown(container)).not.toContain('r1');
    const flowing = shown(container).length - 1;
    expect(
      parseFloat(wrapper.style.paddingTop) +
        flowing * 28 +
        parseFloat(wrapper.style.paddingBottom),
    ).toBe(100 * 28 + 300);
  });

  // 一覧が編集中の行より上へ離れても、その行は元の位置に描かれたまま残る（#1836）。
  test('the edited row stays drawn at its place while the list is far above it', () => {
    const rows = Array.from({ length: 100 }, (_, i) =>
      row(`r${i}`, '', { is_editing: i === 99 }),
    );
    const { container } = drawn(rows);

    const kept = container.querySelector<HTMLElement>('[data-row-id="r99"]');
    expect([kept?.style.position, kept?.style.top]).toEqual([
      'absolute',
      `${99 * 28}px`,
    ]);
    expect(shown(container)).not.toContain('r98');
  });

  // 項目までのスクロールは、その項目を一覧の高さの1割だけ下に置く。滑らかにするかは、コアが決める。
  test('a scroll to an item puts it a tenth of the list down, smooth as the core says', () => {
    const { list, asked } = drawn([row('a'), row('b'), row('c'), row('d')]);
    const scrolled: ScrollToOptions[] = [];
    list.scrollTo = ((options: ScrollToOptions) =>
      scrolled.push(options)) as typeof list.scrollTo;

    asked.scroller?.('d', true);
    asked.scroller?.('a', false);
    asked.scroller?.('x', false);

    expect(scrolled).toEqual([
      { top: 52, behavior: 'smooth' },
      { top: 0, behavior: 'auto' },
    ]);
  });

  // 一覧がまだ1行も描いていない行へのスクロールは、一番上へのスクロールになる。コアが行を足したのと同じ変化で頼んだときである。
  test('a scroll to a row the list has not drawn yet goes to the top', () => {
    const { list, wasm, asked } = drawn([]);
    const scrolled: ScrollToOptions[] = [];
    list.scrollTo = ((options: ScrollToOptions) =>
      scrolled.push(options)) as typeof list.scrollTo;
    // The core has the row, and React has not drawn it yet
    wasm.push([{ kind: 'Insert', at: 0, item: row('a') }]);

    asked.scroller?.('a', false);

    expect(scrolled).toEqual([{ top: 0, behavior: 'auto' }]);
  });

  // アウトラインがなくなると、スクロールの役も外れる。
  test('without the outline nothing scrolls to an item', () => {
    const { asked, unmount } = drawn([row('a')]);

    unmount();

    expect(asked.scroller).toBeNull();
    expect(asked.pager).toBeNull();
  });

  // ページのスクロールは、一覧の見えている高さだけ、半画面ならその半分だけ、すぐに動く。
  // 行き先は整数の位置で、半画面は上へも下へも同じだけ動く。半画面下げて上げると、元の位置に戻る。
  test('a scroll of the page moves the list by its shown height, or by half of it, at once, to a whole pixel', () => {
    const { list, asked } = drawn([row('a')]);
    const scrolled: ScrollToOptions[] = [];
    list.scrollTo = ((options: ScrollToOptions) =>
      scrolled.push(options)) as typeof list.scrollTo;
    list.scrollTop = 1000;
    Object.defineProperty(list, 'clientHeight', { value: 571 });

    for (const kind of ['Down', 'Up', 'HalfDown', 'HalfUp'] as const) {
      asked.pager?.({ kind });
    }

    expect(scrolled).toEqual([
      { top: 1571, behavior: 'instant' },
      { top: 429, behavior: 'instant' },
      { top: 1286, behavior: 'instant' },
      { top: 714, behavior: 'instant' },
    ]);
  });
});

// 選択カーソルの項目を見せるスクロール
describe('the scroll that shows the item at the cursor of the selection', () => {
  /** The outline of 40 rows, and the scrolls it asks the list for. */
  function revealing() {
    const rows = Array.from({ length: 40 }, (_, i) => row(`r${i}`));
    const drawnOutline = drawn(rows);
    const scrolled: ScrollToOptions[] = [];
    drawnOutline.list.scrollTo = ((options: ScrollToOptions) =>
      scrolled.push(options)) as typeof drawnOutline.list.scrollTo;
    return { ...drawnOutline, scrolled };
  }

  // 全部見えている行には動かず、上に出た行は上の端に、下に出た行は下の端に合うまで、すぐに動く（#1838）。
  test('a row seen whole stays, and a row out of the screen comes to the nearest edge at once', () => {
    const { list, asked, scrolled } = revealing();
    // Row i is from 28 + 28i to 56 + 28i, below the header; the list shows 100 to 700
    list.scrollTop = 100;

    asked.revealer?.('r5');
    asked.revealer?.('r1');
    asked.revealer?.('r30');

    expect(scrolled).toEqual([
      { top: 56, behavior: 'instant' },
      { top: 296, behavior: 'instant' },
    ]);
  });

  // 画面より高い行は、見えている所を問わず、上の端を画面の上に合わせる（#1838）。
  test('a row taller than the screen comes to its top', () => {
    const { list, asked, scrolled } = revealing();
    Object.defineProperty(list, 'clientHeight', { value: 20 });

    list.scrollTop = 0;
    asked.revealer?.('r30');
    list.scrollTop = 870;
    asked.revealer?.('r30');

    expect(scrolled).toEqual([
      { top: 868, behavior: 'instant' },
      { top: 868, behavior: 'instant' },
    ]);
  });
});

// 項目を選んでいる間のキーとクリック
describe('the keys and clicks while items are selected', () => {
  const chord = (key: string, ctrl = false) => ({
    key:
      key === 'Delete'
        ? { kind: 'Delete' as const }
        : { kind: 'Letter' as const, value: key },
    shift: false,
    ctrl,
    alt: false,
    cmd: false,
  });

  // ページのキーは、選択のキーとしてコアに渡る。コアが受け取れば、ブラウザには渡さない。
  test('a key goes to the core as a key of the selection, and the browser drops it when taken', () => {
    const { wasm } = drawn([row('a')], true);

    const taken = !fireEvent.keyDown(document.body, { key: 'Delete' });
    wasm.takesKeys = false;
    const left = !fireEvent.keyDown(document.body, { key: 'Delete' });

    expect([taken, left]).toEqual([true, false]);
    expect(wasm.presses).toEqual([
      { kind: 'InSelection', chord: chord('Delete') },
      { kind: 'InSelection', chord: chord('Delete') },
    ]);
  });

  // Ctrl+CとCtrl+Xは、キーをコアに渡す前に、クリップボードへの書き込みを始める。
  test('Ctrl+C and Ctrl+X begin the write of the clipboard before the key goes to the core', () => {
    const { wasm } = drawn([row('a')], true);

    fireEvent.keyDown(document.body, { key: 'c', ctrlKey: true });
    fireEvent.keyDown(document.body, { key: 'X', metaKey: true });
    fireEvent.keyDown(document.body, { key: 'v', ctrlKey: true });
    fireEvent.keyDown(document.body, { key: 'c' });

    expect(wasm.copies).toBe(2);
    expect(wasm.presses).toHaveLength(4);
  });

  // コピーとカットの出来事は、Ctrl+CとCtrl+Xとしてコアに渡る。ブラウザは何もコピーしない。
  test('a copy and a cut go to the core as Ctrl+C and Ctrl+X, and the browser copies nothing', () => {
    const { wasm } = drawn([row('a')], true);

    const copied = !fireEvent.copy(document.body);
    const cut = !fireEvent.cut(document.body);

    expect([copied, cut]).toEqual([true, true]);
    expect(wasm.copies).toBe(2);
    expect(wasm.presses).toEqual([
      { kind: 'InSelection', chord: chord('c', true) },
      { kind: 'InSelection', chord: chord('x', true) },
    ]);
  });

  // 選択の外のクリックは、コアに知らせる。
  test('a click outside is told to the core', () => {
    const { wasm } = drawn([row('a')], true);

    fireEvent.click(document.body);

    expect(wasm.events).toEqual([{ kind: 'SelectionClickOutside' }]);
  });

  // 確認のダイアログのキーとクリックは、ダイアログのものである。コアの知らないキーも、渡さない。
  test('the keys and clicks of the confirm dialog are its own, and a key the core does not know is not sent', () => {
    const { wasm } = drawn([row('a')], true);
    const overlay = document.createElement('div');
    overlay.className = 'confirm-overlay';
    overlay.dataset.takesKeys = '';
    const button = document.createElement('button');
    overlay.append(button);
    document.body.append(overlay);

    fireEvent.keyDown(button, { key: 'Delete' });
    fireEvent.click(button);
    fireEvent.keyDown(document.body, { key: 'F1' });

    expect(wasm.presses).toEqual([]);
    expect(wasm.events).toEqual([]);
    overlay.remove();
  });

  // ダイアログがEscapeで閉じてからキーが文書に届いても、そのEscapeはダイアログのもので、選択を解かない。
  test('Escape that closed the dialog before it reached the page is the dialog’s', () => {
    const { wasm } = drawn([row('a')], true);
    const overlay = document.createElement('div');
    overlay.className = 'confirm-overlay';
    overlay.dataset.takesKeys = '';
    const button = document.createElement('button');
    overlay.append(button);
    document.body.append(overlay);
    // The dialog takes itself away on its own Escape, as React draws it again at once
    overlay.addEventListener('keydown', () => overlay.remove());

    fireEvent.keyDown(button, { key: 'Escape' });

    expect(wasm.presses).toEqual([]);
  });

  // 選択中でも、検索欄のような文字の入力欄に来たキーは、選択のキーとしてコアに渡さない（#1838）。
  test('a key in a field of text is no key of the selection', () => {
    const { wasm } = drawn([row('a')], true);
    const input = document.createElement('input');
    document.body.append(input);

    // The editor of an item too: a key it leaves to its text is no key of the selection
    const editor = document.createElement('textarea');
    document.body.append(input, editor);

    for (const key of ['ArrowDown', 'Enter', 'Backspace', 'Escape']) {
      fireEvent.keyDown(input, { key });
      fireEvent.keyDown(editor, { key });
    }

    expect(wasm.presses).toEqual([]);
    input.remove();
    editor.remove();
  });

  // 選択中、フォーカスのあるボタンの矢印はコアに渡るが、EnterとSpaceはボタンを押すので渡さない（#1838）。
  test('an arrow on a focused button goes to the core, and Enter and Space press the button', () => {
    const { wasm } = drawn([row('a')], true);
    const button = document.createElement('button');
    document.body.append(button);

    fireEvent.keyDown(button, { key: 'Enter' });
    fireEvent.keyDown(button, { key: ' ' });
    fireEvent.keyDown(button, { key: 'ArrowDown' });

    expect(
      wasm.presses.map(p => (p.kind === 'InSelection' ? p.chord.key : null)),
    ).toEqual([{ kind: 'Down' }]);
    button.remove();
  });

  // 選択中、フォーカスのあるチェックボックスのEnterはコアに渡り、Spaceはチェックボックスを押すので渡さない。リンクのEnterはリンクをたどるので渡さない（#1838）。
  test('Enter on a focused checkbox goes to the core, and Space on it and Enter on a link do not', () => {
    const { wasm } = drawn([row('a')], true);
    const checkbox = document.createElement('input');
    checkbox.type = 'checkbox';
    const link = document.createElement('a');
    link.href = '#somewhere';
    document.body.append(checkbox, link);

    fireEvent.keyDown(checkbox, { key: 'Enter' });
    fireEvent.keyDown(checkbox, { key: ' ' });
    fireEvent.keyDown(link, { key: 'Enter' });

    expect(
      wasm.presses.map(p => (p.kind === 'InSelection' ? p.chord.key : null)),
    ).toEqual([{ kind: 'Enter' }]);
    checkbox.remove();
    link.remove();
  });

  // メニューやダイアログが開いている間は、選択のキーをコアに渡さない（#1838）。
  test('no key of the selection goes to the core while a menu is open', () => {
    const { wasm } = drawn([row('a')], true);
    const menu = document.createElement('div');
    menu.dataset.takesKeys = '';
    document.body.append(menu);

    for (const key of ['ArrowDown', 'Enter', 'Escape', 'Delete']) {
      fireEvent.keyDown(document.body, { key });
    }

    expect(wasm.presses).toEqual([]);
    menu.remove();
  });

  // 選択をやめると、ページのクリックとコピーはコアに届かない。キーは、選択のキーでなく、ページのキーとして渡る（#1838）。
  test('once the selection ends, the clicks and copies of the page do not reach the core, and a key is one of the page', () => {
    const { wasm } = drawn([row('a')], true);
    act(() =>
      wasm.push(
        [],
        [{ kind: 'Outline', value: outline({ selection_mode: false }) }],
      ),
    );

    fireEvent.click(document.body);
    fireEvent.copy(document.body);
    fireEvent.keyDown(document.body, { key: 'Delete' });

    expect(wasm.events).toEqual([]);
    expect(wasm.presses.map(p => p.kind)).toEqual(['OnPage']);
  });
});

// 何も選んでいない間のキー
describe('the keys while nothing is selected', () => {
  // ページに来た取り消しとやり直しは、コアに渡る。選択を消した直後のためである。
  test('Undo and Redo that reach the page go to the core, as right after a deletion', () => {
    const { wasm } = drawn([row('a')]);

    fireEvent.keyDown(document.body, { key: 'z', ctrlKey: true });
    fireEvent.keyDown(document.body, { key: 'Y', metaKey: true });

    expect(
      wasm.presses.map(p => (p.kind === 'OnPage' ? p.chord.key : null)),
    ).toEqual([
      { kind: 'Letter', value: 'z' },
      { kind: 'Letter', value: 'y' },
    ]);
  });

  // ページに来たPageDownとPageUpは、Shiftと一緒でも、コアに渡る。コアが受け取れば、ブラウザには渡さない。
  test('PageDown and PageUp that reach the page go to the core, with Shift too, and the browser drops them when taken', () => {
    const { wasm } = drawn([row('a')]);

    const taken = [
      !fireEvent.keyDown(document.body, { key: 'PageDown' }),
      !fireEvent.keyDown(document.body, { key: 'PageUp', shiftKey: true }),
    ];

    expect(taken).toEqual([true, true]);
    expect(
      wasm.presses.map(p =>
        p.kind === 'OnPage' ? [p.chord.key.kind, p.chord.shift] : null,
      ),
    ).toEqual([
      ['PageDown', false],
      ['PageUp', true],
    ]);
  });

  // ページのほかのキーもコアに渡り、コアが何もしなければ、ブラウザのものである。入力欄に来たキーは、渡さない（#1838）。
  test('other keys of the page go to the core and stay the browser’s when left, and keys in a field are not sent', () => {
    const { wasm } = drawn([row('a')]);
    const input = document.createElement('input');
    document.body.append(input);
    wasm.takesKeys = false;

    const left = !fireEvent.keyDown(document.body, { key: 'Delete' });
    fireEvent.keyDown(input, { key: 'z', ctrlKey: true });
    fireEvent.keyDown(input, { key: 'PageDown' });

    expect(left).toBe(false);
    expect(
      wasm.presses.map(p => (p.kind === 'OnPage' ? p.chord.key : null)),
    ).toEqual([{ kind: 'Delete' }]);
    input.remove();
  });

  // 何も選んでいないページのCtrl+CとCtrl+Xは、クリップボードへの書き込みを始めない。ブラウザのコピーのままである（#1838）。
  test('Ctrl+C and Ctrl+X on the page with nothing selected begin no write of the clipboard', () => {
    const { wasm } = drawn([row('a')]);

    fireEvent.keyDown(document.body, { key: 'c', ctrlKey: true });
    fireEvent.keyDown(document.body, { key: 'x', metaKey: true });

    expect(wasm.copies).toBe(0);
  });

  // 何も選んでいないとき、フォーカスのあるボタンや畳む印からの↓も、ページのキーとしてコアに渡る（#1838）。
  test('Down from a focused button goes to the core as a key of the page', () => {
    const { wasm } = drawn([row('a')]);
    const button = document.createElement('button');
    document.body.append(button);

    fireEvent.keyDown(button, { key: 'ArrowDown' });

    expect(wasm.presses.map(p => p.kind)).toEqual(['OnPage']);
    button.remove();
  });

  // サイドバーの並べ替えのボタンは、閉じている間、キーを止めない。開いた並べ替えのメニューは止める（#1838）。
  test('the closed sort control of the sidebar lets the keys through, and its open menu stops them', () => {
    const { wasm } = drawn([row('a')]);
    const sort = document.createElement('div');
    sort.className = 'index-sort';
    document.body.append(sort);

    fireEvent.keyDown(document.body, { key: 'ArrowDown' });
    const menu = document.createElement('div');
    menu.dataset.takesKeys = '';
    sort.append(menu);
    fireEvent.keyDown(document.body, { key: 'ArrowDown' });

    expect(wasm.presses).toHaveLength(1);
    sort.remove();
  });

  // ページの↓と↑は、画面に一部でも見えている最初と最後の行と一緒に、コアに渡る。スクロールしたあとは、そこで見えている行である（#1838）。
  test('Down and Up on the page go to the core with the first and the last row seen', () => {
    const rows = Array.from({ length: 40 }, (_, i) => row(`r${i}`));
    const { wasm, list } = drawn(rows);

    fireEvent.keyDown(document.body, { key: 'ArrowDown' });
    // The rows begin below the header of 28px; the list shows 600px
    list.scrollTop = 100;
    fireEvent.keyDown(document.body, { key: 'ArrowUp' });

    expect(
      wasm.presses.map(p =>
        p.kind === 'OnPage'
          ? [p.chord.key.kind, p.first_seen, p.last_seen]
          : null,
      ),
    ).toEqual([
      ['Down', 'r0', 'r20'],
      ['Up', 'r2', 'r23'],
    ]);
  });

  // 行のないページでは、見えている行もない（#1838）。
  test('on a page without rows no row is seen', () => {
    const { wasm } = drawn([]);

    fireEvent.keyDown(document.body, { key: 'ArrowDown' });

    expect(wasm.presses).toEqual([
      {
        kind: 'OnPage',
        chord: {
          key: { kind: 'Down' },
          shift: false,
          ctrl: false,
          alt: false,
          cmd: false,
        },
        first_seen: null,
        last_seen: null,
      },
    ]);
  });

  // アウトラインがなくなると、ページのキーは聞かない。
  test('without the outline the page keys are off', () => {
    const { wasm, unmount } = drawn([row('a')]);

    unmount();
    fireEvent.keyDown(document.body, { key: 'z', ctrlKey: true });

    expect(wasm.presses).toEqual([]);
  });
});
