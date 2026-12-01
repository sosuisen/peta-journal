import {
  createEvent,
  fireEvent,
  render,
  screen,
  cleanup,
} from '@testing-library/react';
import { afterEach, describe, expect, test, vi } from 'vitest';
import {
  AtlasDialog,
  type AtlasDialogProps,
  type AtlasTextDialogProps,
  type LinkSuggestions,
} from '.';

afterEach(cleanup);

// The component alone, as a page outside the app draws it: no core, no app state, no provider
function dialog(props: Partial<AtlasTextDialogProps> = {}) {
  const ok =
    vi.fn<(side: string | null, text: string, color: string | null) => void>();
  const cancel = vi.fn<() => void>();
  const drawnWith = (changes: Partial<AtlasTextDialogProps>) => (
    <AtlasDialog
      name="Edit"
      mode="edit"
      text="x"
      previewHtml={text => `<p>${text}</p>`}
      onOk={ok}
      onCancel={cancel}
      {...props}
      {...changes}
    />
  );
  const view = render(drawnWith({}));
  const input = () => screen.getByRole<HTMLTextAreaElement>('textbox');
  /** The same dialog given other props, as a shell draws it again */
  const redraw = (changes: Partial<AtlasTextDialogProps>) =>
    view.rerender(drawnWith(changes));
  return { ok, cancel, input, redraw };
}

/** Some colors a card can take, as a shell gives them */
const COLORS = [
  { name: 'Red', value: '#FFCAC4' },
  { name: 'White', value: '#FFFFFF' },
  { name: 'Gray', value: '#E0E0E0' },
];

/** The names offered for a link, and what the dialog asked of them */
function links(shown: LinkSuggestions['shown']) {
  const asked: unknown[][] = [];
  const given: LinkSuggestions = {
    shown,
    moved: box => asked.push(['moved', box.value, box.selectionStart]),
    key: key => {
      asked.push(['key', key]);
      return key === 'Enter' ? { text: '[[Tools]] x', cursor: 9 } : undefined;
    },
    picked: (text, cursor, title) => {
      asked.push(['picked', text, cursor, title]);
      return {
        text: `${text.slice(0, 2)}${title}]]`,
        cursor: 2 + title.length,
      };
    },
    close: () => asked.push(['close']),
    changed: (box, typedIn) => {
      asked.push(['changed', box.value, box.selectionStart, typedIn]);
      return typedIn && box.value.endsWith('[[')
        ? { text: `${box.value}]]`, cursor: box.value.length }
        : undefined;
    },
  };
  return { given, asked };
}

// テキストのダイアログ（単体）
describe('the dialog of a text, alone', () => {
  // 名前のダイアログを、編集のタブで開く。本文は複数行の入力に出て、カーソルは終わりにある。
  test('it opens by its name on the edit tab, with the text in a box of several lines and the cursor at its end', () => {
    const { input } = dialog({ text: 'one\ntwo' });

    expect(screen.getByRole('dialog', { name: 'Edit' })).toBeTruthy();
    expect(input().tagName).toBe('TEXTAREA');
    expect(input().value).toBe('one\ntwo');
    expect(input().readOnly).toBe(false);
    expect(input().placeholder).toBe('Text');
    expect(document.activeElement).toBe(input());
    expect(input().selectionStart).toBe(7);
    expect(
      screen.getByRole('tab', { name: 'Edit' }).getAttribute('aria-selected'),
    ).toBe('true');
    expect(screen.queryByRole('radio')).toBeNull();
  });

  // OKとCtrl+Enterは書いたものを渡す。Enterは改行を入れるだけである。EscapeとCancelとダイアログの外の押下は、Cancelである。
  test('OK and Ctrl with Enter give what is written; Enter only breaks the line; Escape, Cancel and a press beside are Cancel', () => {
    const first = dialog();
    fireEvent.change(first.input(), { target: { value: 'a\nb' } });
    const enter = createEvent.keyDown(first.input(), { key: 'Enter' });
    fireEvent(first.input(), enter);
    fireEvent.keyDown(first.input(), { key: 'a', ctrlKey: true });
    const ctrlEnter = createEvent.keyDown(first.input(), {
      key: 'Enter',
      ctrlKey: true,
    });
    fireEvent(first.input(), ctrlEnter);
    fireEvent.change(first.input(), { target: { value: 'c' } });
    fireEvent.keyDown(first.input(), {
      key: 'Enter',
      metaKey: true,
      isComposing: true,
    });
    fireEvent.click(screen.getByRole('button', { name: 'OK' }));
    cleanup();

    const second = dialog();
    const escape = createEvent.keyDown(second.input(), { key: 'Escape' });
    fireEvent(second.input(), escape);
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    fireEvent.mouseDown(second.input());
    const inside = second.cancel.mock.calls.length;
    fireEvent.mouseDown(
      document.querySelector('.atlas-dialog-overlay') as Element,
    );

    expect(enter.defaultPrevented).toBe(false);
    expect(ctrlEnter.defaultPrevented).toBe(true);
    expect(escape.defaultPrevented).toBe(true);
    expect(first.ok.mock.calls).toEqual([
      [null, 'a\nb', null],
      [null, 'c', null],
    ]);
    expect(first.cancel).not.toHaveBeenCalled();
    expect(inside).toBe(2);
    expect(second.cancel).toHaveBeenCalledTimes(3);
    expect(second.ok).not.toHaveBeenCalled();
  });

  // 辺のあるもの（グループとコールアウト）は、今の辺から選び、OKが選んだ辺を渡す。
  test('a side starts at its own and OK gives the one picked', () => {
    const { ok } = dialog({ side: 'left' });
    const picked = (name: string) =>
      screen.getByRole<HTMLInputElement>('radio', { name }).checked;
    const before = ['Top', 'Bottom', 'Left', 'Right'].map(picked);

    fireEvent.click(screen.getByRole('radio', { name: 'Right' }));
    fireEvent.click(screen.getByRole('button', { name: 'OK' }));

    expect(before).toEqual([false, false, true, false]);
    expect(ok.mock.calls).toEqual([['right', 'x', null]]);
  });

  // 色を選べるもの（ノーマルカード）は、入力の下に、渡された色を、見本と名前の凡例つきのラジオの組として並べる。始めの色に印が付いている。
  test('the colors given are a group of radios under the box, each with a swatch and its name, the one to start at checked', () => {
    const { input } = dialog({
      colors: { offered: COLORS, picked: '#FFFFFF' },
    });

    const group = screen.getByRole('radiogroup', { name: 'Color' });
    const radios = screen.getAllByRole<HTMLInputElement>('radio');
    const legend = radios.map(radio => {
      const label = radio.closest('label') as HTMLLabelElement;
      const swatch = label.querySelector<HTMLElement>('.atlas-dialog-swatch');
      return [label.textContent, swatch?.style.backgroundColor];
    });

    expect(legend).toEqual([
      ['Red', 'rgb(255, 202, 196)'],
      ['White', 'rgb(255, 255, 255)'],
      ['Gray', 'rgb(224, 224, 224)'],
    ]);
    expect(radios.map(radio => radio.checked)).toEqual([false, true, false]);
    expect(radios.every(radio => group.contains(radio))).toBe(true);
    expect(
      input().compareDocumentPosition(group) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
  });

  // OKは、選んだ色を、本文と一緒に渡す。色を選び直さなければ、始めの色を渡す。Previewのタブでも色は選べる。
  test('OK gives the color picked with the text, the one it started at when none was picked, and a color is picked on the Preview tab too', () => {
    const colors = { offered: COLORS, picked: '#FFFFFF' };
    const kept = dialog({ colors });
    fireEvent.click(screen.getByRole('button', { name: 'OK' }));
    cleanup();

    const changed = dialog({ colors });
    fireEvent.click(screen.getByRole('tab', { name: 'Preview' }));
    fireEvent.click(screen.getByRole('radio', { name: 'Red' }));
    const checked = screen
      .getAllByRole<HTMLInputElement>('radio')
      .map(radio => radio.checked);
    fireEvent.click(screen.getByRole('button', { name: 'OK' }));

    expect(kept.ok.mock.calls).toEqual([[null, 'x', '#FFFFFF']]);
    expect(checked).toEqual([true, false, false]);
    expect(changed.ok.mock.calls).toEqual([[null, 'x', '#FFCAC4']]);
  });

  // Previewは、そのタブのパネルに、渡されたHTMLを描き、描いたあとの手直しを呼ぶ。中のリンクは開かない。編集に戻っても、書いたものはそのままである。
  test('the Preview draws the HTML given for what is written in the panel of its tab, lets it be finished, and opens no link', () => {
    const drawn = vi.fn<(content: HTMLElement) => void>();
    const { input, redraw } = dialog({
      previewHtml: text => `<p><a href="/x">${text}</a></p>`,
      drawn,
    });
    fireEvent.change(input(), { target: { value: 'a **b**' } });

    fireEvent.click(screen.getByRole('tab', { name: 'Preview' }));
    const content = document.querySelector(
      '.atlas-dialog-preview .item-content',
    ) as HTMLElement;
    const html = content.innerHTML;
    const inPanel = screen.getByRole('tabpanel').contains(content);
    const click = createEvent.click(content.querySelector('a') as Element);
    fireEvent(content.querySelector('a') as Element, click);
    const noBox = screen.queryByRole('textbox') === null;
    const drawnOnce = drawn.mock.calls.length;
    // A shell that draws the HTML anew, as for another folder of the tags
    redraw({ previewHtml: text => `<p>${text}!</p>`, drawn });
    const again = content.innerHTML;
    fireEvent.click(screen.getByRole('tab', { name: 'Edit' }));

    expect(html).toBe('<p><a href="/x">a **b**</a></p>');
    expect(inPanel).toBe(true);
    expect(drawnOnce).toBe(1);
    expect(again).toBe('<p>a **b**!</p>');
    expect(drawn.mock.calls).toEqual([[content], [content]]);
    expect(click.defaultPrevented).toBe(true);
    expect(noBox).toBe(true);
    expect(input().value).toBe('a **b**');
  });

  // 見るだけのダイアログは、本文を変えられず、ボタンはCancelだけで、辺もない。Previewはある。
  test('a dialog to view only cannot change the text, has Cancel alone and no side, and has the Preview', () => {
    const { input, cancel, ok } = dialog({
      name: 'View Text',
      mode: 'view',
      text: 'read **me**',
      side: 'left',
    });
    fireEvent.keyDown(input(), { key: 'Enter', ctrlKey: true });
    const buttons = screen
      .getAllByRole('button')
      .map(button => button.textContent);
    const tabs = screen.getAllByRole('tab').map(tab => tab.textContent);

    fireEvent.click(screen.getByRole('tab', { name: 'Preview' }));
    const html = document.querySelector(
      '.atlas-dialog-preview .item-content',
    )?.innerHTML;
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));

    expect(screen.getByRole('dialog', { name: 'View Text' })).toBeTruthy();
    expect(buttons).toEqual(['Cancel']);
    expect(tabs).toEqual(['Text', 'Preview']);
    expect(ok).not.toHaveBeenCalled();
    expect(screen.queryByRole('radio')).toBeNull();
    expect(html).toBe('<p>read **me**</p>');
    expect(cancel).toHaveBeenCalledTimes(1);
  });

  // 見るだけのダイアログの本文は、読むだけの入力にある
  test('the text of a dialog to view only is in a box that is read only', () => {
    const { input } = dialog({ mode: 'view', text: 'read' });

    expect(input().readOnly).toBe(true);
    expect(input().value).toBe('read');
    expect(input().hasAttribute('placeholder')).toBe(false);
  });
});

// Previewだけのダイアログ（単体）。Markdownを受け取らない、静的サイトの形である
describe('the dialog of a Preview alone', () => {
  /** The dialog as a static site draws it: the HTML alone, no Markdown */
  function preview(html: string, drawn?: (content: HTMLElement) => void) {
    const cancel = vi.fn<() => void>();
    render(
      <AtlasDialog
        name="View Text"
        mode="preview"
        html={html}
        drawn={drawn}
        onCancel={cancel}
      />,
    );
    const content = document.querySelector(
      '.atlas-dialog-preview .item-content',
    ) as HTMLElement;
    return { cancel, content };
  }

  // 名前と、渡されたHTMLのPreviewと、Cancelだけを出す。タブも入力もなく、描いたあとの手直しを呼ぶ。
  test('it shows its name, the HTML given as the Preview and Cancel alone, with no tab and no box, and lets the HTML be finished', () => {
    const drawn = vi.fn<(content: HTMLElement) => void>();
    const { content } = preview('<p>read <b>me</b></p>', drawn);

    expect(screen.getByRole('dialog', { name: 'View Text' })).toBeTruthy();
    expect(content.innerHTML).toBe('<p>read <b>me</b></p>');
    expect(drawn.mock.calls).toEqual([[content]]);
    expect(screen.queryByRole('tablist')).toBeNull();
    expect(screen.queryByRole('tab')).toBeNull();
    expect(screen.queryByRole('tabpanel')).toBeNull();
    expect(screen.queryByRole('textbox')).toBeNull();
    expect(screen.queryByRole('radio')).toBeNull();
    expect(
      screen.getAllByRole('button').map(button => button.textContent),
    ).toEqual(['Cancel']);
  });

  // Escape、Cancel、ダイアログの外の押下は、Cancelである。開いたときにダイアログがフォーカスを持つので、Escapeが届く。ダイアログはTabでは止まらない。中の押下とCtrl+Enterは何もしない。
  test('Escape, Cancel and a press beside are Cancel, and the dialog takes the focus so that Escape reaches it, but is no stop of Tab', () => {
    const { cancel, content } = preview('<p>read</p>');
    const box = screen.getByRole('dialog');
    const focused = document.activeElement;

    fireEvent.mouseDown(content);
    fireEvent.keyDown(focused as Element, { key: 'Enter', ctrlKey: true });
    const inside = cancel.mock.calls.length;
    const escape = createEvent.keyDown(focused as Element, { key: 'Escape' });
    fireEvent(focused as Element, escape);
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    fireEvent.mouseDown(
      document.querySelector('.atlas-dialog-overlay') as Element,
    );

    expect(focused).toBe(box);
    expect(box.tabIndex).toBe(-1);
    expect(inside).toBe(0);
    expect(escape.defaultPrevented).toBe(true);
    expect(cancel).toHaveBeenCalledTimes(3);
  });

  // 中のリンクは、ふつうのHTMLのリンクである。押したことをダイアログは止めず、ブラウザーに任せる。ダイアログは閉じない。
  test('a link in it is a plain link of HTML: the click is left to the browser, and the dialog stays', () => {
    const { cancel, content } = preview(
      '<p><a href="#there">there</a> <a href="#new" target="_blank">new</a></p>',
    );
    const [same, other] = [...content.querySelectorAll('a')];
    const beyond = vi.fn<(event: MouseEvent) => void>();
    document.addEventListener('click', beyond);

    const click = createEvent.click(same);
    fireEvent(same, click);
    document.removeEventListener('click', beyond);

    expect(click.defaultPrevented).toBe(false);
    expect(beyond).toHaveBeenCalledTimes(1);
    expect(same.getAttribute('target')).toBeNull();
    expect(other.getAttribute('target')).toBe('_blank');
    expect(cancel).not.toHaveBeenCalled();
    expect(screen.queryByRole('dialog')).not.toBeNull();
  });
});

// 型で、Markdownのない編集や、OKやMarkdownのあるPreviewは書けない。tscが確かめる。
test('the types refuse an edit without its text, and a Preview alone with a text or an OK', () => {
  const onCancel = () => {};
  const refused: AtlasDialogProps[] = [
    // @ts-expect-error an edit takes its text and the HTML of its Preview
    { name: 'Edit', mode: 'edit', onCancel },
    // @ts-expect-error a view takes its text too
    { name: 'View Text', mode: 'view', html: '<p>x</p>', onCancel },
    // @ts-expect-error a Preview alone has nothing to OK
    { name: 'View Text', mode: 'preview', html: '', onOk: () => {}, onCancel },
    // @ts-expect-error a Preview alone takes no Markdown
    { name: 'View Text', mode: 'preview', html: '', text: 'x', onCancel },
    // @ts-expect-error a Preview alone takes its HTML
    { name: 'View Text', mode: 'preview', onCancel },
  ];
  const taken: AtlasDialogProps = {
    name: 'View Text',
    mode: 'preview',
    html: '<p>x</p>',
    onCancel,
  };

  expect(refused).toHaveLength(5);
  expect(Object.keys(taken).sort()).toEqual([
    'html',
    'mode',
    'name',
    'onCancel',
  ]);
});

// `[[`のページ名の候補（単体）
describe('the page names offered for a link, alone', () => {
  // 入力が変わるたびに、変わったことと、カーソルのある箱を渡す
  test('each change of the text gives the box, as changed and as where the cursor is', () => {
    const { given, asked } = links(null);
    const { input } = dialog({ links: given });

    fireEvent.change(input(), { target: { value: '[[To]]' } });

    expect(asked).toEqual([
      ['changed', '[[To]]', 6, false],
      ['moved', '[[To]]', 6],
    ]);
  });

  // 打った文は、渡された書き換えの文になり、カーソルはその位置に置かれる。書き換えのないときは、打ったままである。
  test('a typed text becomes what it is rewritten to, with the cursor where that says, and stays as typed without one', () => {
    const { given, asked } = links(null);
    const { input } = dialog({ text: 'a', links: given });

    fireEvent.input(input(), {
      target: { value: 'a[[' },
      inputType: 'insertText',
    });
    const closed = [input().value, input().selectionStart];
    fireEvent.input(input(), {
      target: { value: 'a[[]' },
      inputType: 'deleteContentBackward',
    });

    expect(closed).toEqual(['a[[]]', 3]);
    expect(asked.filter(a => a[0] === 'changed')).toEqual([
      ['changed', 'a[[', 3, true],
      ['changed', 'a[[]', 4, false],
    ]);
    expect(input().value).toBe('a[[]');
  });

  // 候補は、渡された位置に、選ばれたものに印を付けて出る。押した名前は、カーソルのリンクに入り、候補は閉じる。
  test('the names show where they are given, the selected one marked, and a click puts one in the link', () => {
    const { given, asked } = links({
      titles: ['Todo', 'Tools'],
      selected: 1,
      x: 10,
      y: 20,
    });
    const { input } = dialog({ text: '[[To]]', links: given });
    const list = document.querySelector(
      '.atlas-dialog-suggestions',
    ) as HTMLElement;
    const names = [...list.children].map(n => [n.textContent, n.className]);

    const beyond = vi.fn();
    document.addEventListener('mousedown', beyond);
    const press = createEvent.mouseDown(screen.getByText('Todo'));
    fireEvent(screen.getByText('Todo'), press);
    document.removeEventListener('mousedown', beyond);

    expect([list.style.left, list.style.top]).toEqual(['10px', '20px']);
    expect(names).toEqual([
      ['Todo', 'atlas-dialog-suggestion'],
      ['Tools', 'atlas-dialog-suggestion selected'],
    ]);
    expect(asked).toEqual([['picked', '[[To]]', 6, 'Todo'], ['close']]);
    expect(input().value).toBe('[[Todo]]');
    expect(input().selectionStart).toBe(6);
    expect(screen.queryByRole('dialog')).not.toBeNull();
    // The box keeps the focus, and the press goes no further than the name
    expect(press.defaultPrevented).toBe(true);
    expect(beyond).not.toHaveBeenCalled();
  });

  // 名前が1つもないときは、候補の欄を出さない
  test('no names show no list', () => {
    const { given } = links({ titles: [], selected: 0, x: 0, y: 0 });
    dialog({ links: given });

    expect(document.querySelector('.atlas-dialog-suggestions')).toBeNull();
  });

  // 候補がある間、上下の矢印とEscapeとEnterは候補のものである。Enterで渡された書き換えの文とカーソルが入力欄に入り、OKにならない。
  test('while names show, the arrows, Escape and Enter are theirs, and the box takes what Enter rewrites', () => {
    const { given, asked } = links({
      titles: ['Todo', 'Tools'],
      selected: 1,
      x: 0,
      y: 0,
    });
    const { input, ok, cancel } = dialog({ text: '[[To]]', links: given });

    fireEvent.keyDown(input(), { key: 'ArrowDown' });
    fireEvent.keyDown(input(), { key: 'ArrowUp' });
    fireEvent.keyDown(input(), { key: 'Escape' });
    fireEvent.keyDown(input(), { key: 'Enter' });

    expect(asked.filter(a => a[0] === 'key')).toEqual([
      ['key', 'ArrowDown'],
      ['key', 'ArrowUp'],
      ['key', 'Escape'],
      ['key', 'Enter'],
    ]);
    expect([input().value, input().selectionStart]).toEqual(['[[Tools]] x', 9]);
    expect(cancel).not.toHaveBeenCalled();
    expect(ok).not.toHaveBeenCalled();
  });

  // ダイアログが閉じるときは、候補も閉じる
  test('the names close with the dialog, by the last links it was given', () => {
    const first = links(null);
    const last = links(null);
    const { redraw } = dialog({ links: first.given });
    redraw({ links: last.given });

    cleanup();

    expect(first.asked).toEqual([]);
    expect(last.asked).toEqual([['close']]);
  });
});

// モジュールは、Reactと自分の中のものだけを読む。アプリの外のページが、そのまま使える。
test('the module imports React and its own files alone', () => {
  // The text of each file of the module but the tests, as Vite reads it
  const sources = import.meta.glob<string>(
    ['./*.ts', './*.tsx', '!./*.test.*'],
    {
      query: '?raw',
      import: 'default',
      eager: true,
    },
  );
  const imports = Object.values(sources).flatMap(source =>
    [...source.matchAll(/from\s+'([^']+)'|import\s+'([^']+)'/g)].map(
      m => m[1] ?? m[2],
    ),
  );

  expect(Object.keys(sources).sort()).toEqual([
    './AtlasDialog.tsx',
    './index.ts',
  ]);
  expect(imports.filter(i => i !== 'react' && !i.startsWith('./'))).toEqual([]);
});
