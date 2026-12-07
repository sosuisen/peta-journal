import { Page, expect } from '@playwright/test';
import {
  Server,
  editorOf,
  openEditor,
  openPage,
  shownBodies,
  test,
} from './support';

test.describe('outline editing', () => {
  let server: Server;
  let pageId: string;

  test.beforeEach(async ({ page, request }) => {
    server = new Server(request);
    const doc = await server.newDocPage('e2e');
    pageId = doc.id;
    await openPage(page, doc.title);
  });

  /** Opens the editor of the only item on the page and returns its id. */
  async function openFirstEditor(page: Page): Promise<string> {
    const [first] = await server.items(pageId);
    await openEditor(page, first.id);
    return first.id;
  }

  // 文字を打ってEnterを押すと2つめの項目ができ、両方がサーバーに届く。
  test('typing and Enter make a second item, and both reach the server', async ({
    page,
  }) => {
    const firstId = await openFirstEditor(page);

    await page.keyboard.type('first line');
    await page.keyboard.press('Enter');
    await page.keyboard.type('second line');

    const items = await server.itemsSettled(
      pageId,
      items => items.length === 2 && items[1].body === 'second line',
    );
    expect(items.map(i => i.body)).toEqual(['first line', 'second line']);
    expect(items[0].id).toBe(firstId);
    await expect(editorOf(page, items[1].id)).toBeFocused();
  });

  // Enterのすぐ後のTabは、上の項目ではなく新しい項目を字下げする。
  test('Tab right after Enter indents the new item, not the one above', async ({
    page,
  }) => {
    await openFirstEditor(page);
    await page.keyboard.type('parent');

    // No pause between the keys: the new editor is not on screen yet when Tab arrives
    await page.keyboard.press('Enter');
    await page.keyboard.press('Tab');
    await page.keyboard.type('child');

    const items = await server.itemsSettled(
      pageId,
      items => items.length === 2 && items[1].body === 'child',
    );
    expect(items.map(i => `${i.level}:${i.body}`)).toEqual([
      '1:parent',
      '2:child',
    ]);
  });

  // Enterのすぐ後に打った文字は、新しい項目にだけ入る。
  test('text typed right after Enter goes into the new item only', async ({
    page,
  }) => {
    await openFirstEditor(page);
    await page.keyboard.type('alpha');

    await page.keyboard.press('Enter');
    await page.keyboard.type('beta');

    const items = await server.itemsSettled(
      pageId,
      items => items.length === 2 && items[1].body === 'beta',
    );
    expect(items.map(i => i.body)).toEqual(['alpha', 'beta']);
    expect(await shownBodies(page)).toEqual(['alpha', 'beta']);
  });

  // 文の途中でのEnterのすぐ後に打った文字は、下へ移った文字の前に入る。
  test('text typed right after Enter in the middle goes in front of the text that moved down', async ({
    page,
  }) => {
    await openFirstEditor(page);
    await page.keyboard.type('alpha-beta');
    for (let i = 0; i < 4; i++) await page.keyboard.press('ArrowLeft');

    await page.keyboard.press('Enter');
    await page.keyboard.type('gamma-');

    const items = await server.itemsSettled(
      pageId,
      items => items.length === 2 && items[1].body.length === 10,
    );
    expect(items.map(i => i.body)).toEqual(['alpha-', 'gamma-beta']);
    expect(await shownBodies(page)).toEqual(['alpha-', 'gamma-beta']);
  });

  // Enterは、まだ保存していない打った文字を載せた、1つの要求を送る。
  test('Enter sends one request, which carries the text typed and not saved yet', async ({
    page,
  }) => {
    const firstId = await openFirstEditor(page);
    const writes: string[] = [];
    page.on('request', r => {
      if (r.method() !== 'GET')
        writes.push(
          `${r.method()} ${new URL(r.url()).pathname} ${r.postData()}`,
        );
    });

    await page.keyboard.type('alpha-beta');
    for (let i = 0; i < 4; i++) await page.keyboard.press('ArrowLeft');
    await page.keyboard.press('Enter');

    const items = await server.itemsSettled(
      pageId,
      items => items.length === 2,
    );
    expect(items.map(i => i.body)).toEqual(['alpha-', 'beta']);
    await expect(editorOf(page, items[1].id)).toBeFocused();
    // Longer than the auto-save waits: the typed text must not be saved a second time
    await page.waitForTimeout(600);
    // One batch: the item keeps the text before the cursor, the rest is a new item
    expect(writes.map(w => w.split(' ', 2).slice(0, 2).join(' '))).toEqual([
      'POST /api/items/batch',
    ]);
    const sent = writes[0].slice('POST /api/items/batch '.length);
    const { ops } = JSON.parse(sent);
    expect(ops).toHaveLength(2);
    expect(ops[0]).toMatchObject({ op: 'update', id: firstId, body: 'alpha-' });
    expect(ops[1]).toMatchObject({ op: 'insert', body: 'beta' });
  });

  // すばやく続けた2回のEnterは、それぞれの文字を持つ2つの項目を作る。
  test('two quick Enters in a row make two items, each with its own text', async ({
    page,
  }) => {
    await openFirstEditor(page);

    await page.keyboard.type('a');
    await page.keyboard.press('Enter');
    await page.keyboard.type('b');
    await page.keyboard.press('Enter');
    await page.keyboard.type('c');

    const items = await server.itemsSettled(
      pageId,
      items => items.length === 3 && items[2].body === 'c',
    );
    expect(items.map(i => i.body)).toEqual(['a', 'b', 'c']);
    expect(await shownBodies(page)).toEqual(['a', 'b', 'c']);
  });

  // Enterのすぐ後のBackspaceは、失われずに、打った1文字を消す。
  test('Backspace right after Enter deletes a typed character instead of being lost', async ({
    page,
  }) => {
    await openFirstEditor(page);
    await page.keyboard.type('one');

    await page.keyboard.press('Enter');
    await page.keyboard.type('ab');
    await page.keyboard.press('Backspace');

    const items = await server.itemsSettled(
      pageId,
      items => items.length === 2 && items[1].body === 'a',
    );
    expect(items.map(i => i.body)).toEqual(['one', 'a']);
  });

  // 文の途中のEnterは、残りを新しい項目へ移す。
  test('Enter in the middle of the text moves the rest to the new item', async ({
    page,
  }) => {
    await openFirstEditor(page);
    await page.keyboard.type('headtail');
    await page.keyboard.press('ArrowLeft', { delay: 0 });
    await page.keyboard.press('ArrowLeft');
    await page.keyboard.press('ArrowLeft');
    await page.keyboard.press('ArrowLeft');

    await page.keyboard.press('Enter');
    await page.keyboard.type('X');

    const items = await server.itemsSettled(
      pageId,
      items => items.length === 2 && items[1].body === 'Xtail',
    );
    expect(items.map(i => i.body)).toEqual(['head', 'Xtail']);
  });

  // 先頭でのBackspaceは、項目を上の項目とつなぐ。
  test('Backspace at the start joins the item with the one above', async ({
    page,
  }) => {
    await openFirstEditor(page);
    await page.keyboard.type('one');
    await page.keyboard.press('Enter');
    await page.keyboard.type('two');
    await server.itemsSettled(
      pageId,
      items => items.length === 2 && items[1].body === 'two',
    );

    await page.keyboard.press('Home');
    await page.keyboard.press('Backspace');

    const items = await server.itemsSettled(
      pageId,
      items => items.length === 1,
    );
    expect(items[0].body).toBe('onetwo');
    await expect(editorOf(page, items[0].id)).toBeFocused();
  });

  // Backspaceのすぐ後にカーソルを下へ動かしても、つないだ項目はつないだ文を出したままである。
  test('the joined item keeps showing the joined text when the cursor moves down right after Backspace', async ({
    page,
  }) => {
    await openFirstEditor(page);
    await page.keyboard.type('one');
    await page.keyboard.press('Enter');
    await page.keyboard.type('two');
    await page.keyboard.press('Enter');
    await page.keyboard.type('three');
    const created = await server.itemsSettled(
      pageId,
      items => items.length === 3 && items[2].body === 'three',
    );
    await page.keyboard.press('ArrowUp');
    await expect(editorOf(page, created[1].id)).toBeFocused();

    await page.keyboard.press('Home');
    await page.keyboard.press('Backspace');
    await expect(editorOf(page, created[0].id)).toBeFocused();
    await page.keyboard.press('ArrowDown');

    await expect(editorOf(page, created[2].id)).toBeFocused();
    await server.itemsSettled(
      pageId,
      items => items.length === 2 && items[0].body === 'onetwo',
    );
    await expect.poll(() => shownBodies(page)).toEqual(['onetwo', 'three']);
  });

  // Redoの後にカーソルを下へ動かすと、項目はやり直した文を出す。
  test('the item shows the redone text when the cursor moves down after Redo', async ({
    page,
  }) => {
    await openFirstEditor(page);
    await page.keyboard.type('alpha');
    await page.keyboard.press('Enter');
    await page.keyboard.type('beta');
    const created = await server.itemsSettled(
      pageId,
      items => items.length === 2 && items[1].body === 'beta',
    );
    await page.keyboard.press('ArrowUp');
    await expect(editorOf(page, created[0].id)).toBeFocused();

    await page.keyboard.press('End');
    await page.keyboard.type('X');
    await page.keyboard.press('Control+z');
    await expect(editorOf(page, created[0].id)).toHaveValue('alpha');
    await page.keyboard.press('Control+Shift+z');
    await expect(editorOf(page, created[0].id)).toHaveValue('alphaX');
    await server.itemsSettled(pageId, items => items[0].body === 'alphaX');
    await page.keyboard.press('ArrowDown');

    await expect(editorOf(page, created[1].id)).toBeFocused();
    await expect.poll(() => shownBodies(page)).toEqual(['alphaX', 'beta']);
  });

  // 先頭でのBackspaceの直前に打った文字は、つないだ項目に入ってサーバーに届く。
  test('text typed right before Backspace at the start reaches the server in the joined item', async ({
    page,
  }) => {
    await openFirstEditor(page);
    await page.keyboard.type('one');
    await page.keyboard.press('Enter');
    await server.itemsSettled(
      pageId,
      items => items.length === 2 && items[0].body === 'one',
    );

    // No pause between the keys: the auto-save has not sent the text yet when the items join
    await page.keyboard.type('two');
    await page.keyboard.press('Home');
    await page.keyboard.press('Backspace');

    const items = await server.itemsSettled(
      pageId,
      items => items.length === 1 && items[0].body === 'onetwo',
    );
    expect(items[0].body).toBe('onetwo');
    // The screen joins the items when the answer arrives, after the server has written them
    await expect.poll(() => shownBodies(page)).toEqual(['onetwo']);
  });

  // 末尾でのDeleteの直前に打った文字は、つないだ項目に入ってサーバーに届く。
  test('text typed right before Delete at the end reaches the server in the joined item', async ({
    page,
  }) => {
    const firstId = await openFirstEditor(page);
    await page.keyboard.type('one');
    await page.keyboard.press('Enter');
    await page.keyboard.type('two');
    await server.itemsSettled(
      pageId,
      items => items.length === 2 && items[1].body === 'two',
    );
    await openEditor(page, firstId);

    // No pause between the keys: the auto-save has not sent the text yet when the items join
    await page.keyboard.press('End');
    await page.keyboard.type('!');
    await page.keyboard.press('Delete');

    const items = await server.itemsSettled(
      pageId,
      items => items.length === 1 && items[0].body === 'one!two',
    );
    expect(items[0].body).toBe('one!two');
    // The pending auto-save must not arrive after the join and overwrite it
    await page.waitForTimeout(600);
    expect((await server.items(pageId)).map(i => i.body)).toEqual(['one!two']);
  });

  // 先頭でのBackspaceは、まだ保存していない打った文字を載せた、1つの書き込みの要求で書く。
  test('Backspace at the start writes with one request, which carries the text typed and not saved yet', async ({
    page,
  }) => {
    const firstId = await openFirstEditor(page);
    await page.keyboard.type('one');
    await page.keyboard.press('Enter');
    const [, second] = await server.itemsSettled(
      pageId,
      items => items.length === 2 && items[0].body === 'one',
    );
    const writes: unknown[] = [];
    page.on('request', r => {
      if (r.method() !== 'GET')
        writes.push([
          `${r.method()} ${new URL(r.url()).pathname}`,
          r.postDataJSON(),
        ]);
    });

    await page.keyboard.type('two');
    await page.keyboard.press('Home');
    await page.keyboard.press('Backspace');

    await server.itemsSettled(
      pageId,
      items => items.length === 1 && items[0].body === 'onetwo',
    );
    await expect(editorOf(page, firstId)).toBeFocused();
    // Longer than the auto-save waits: the typed text must not be saved a second time
    await page.waitForTimeout(600);
    // The first is a question, whether another item transcludes the item that goes away
    expect(writes).toEqual([
      ['POST /api/items/transcluded', { itemIds: [second.id] }],
      // The update of the item that takes the text, and the delete of the other (ADR 102)
      [
        'POST /api/items/batch',
        {
          ops: [
            { op: 'update', id: firstId, body: 'onetwo' },
            { op: 'delete', id: second.id },
          ],
        },
      ],
    ]);
  });

  // 末尾でのDeleteは、まだ保存していない打った文字を載せた、1つの書き込みの要求で書く。
  test('Delete at the end writes with one request, which carries the text typed and not saved yet', async ({
    page,
  }) => {
    const firstId = await openFirstEditor(page);
    await page.keyboard.type('one');
    await page.keyboard.press('Enter');
    await page.keyboard.type('two');
    const [, second] = await server.itemsSettled(
      pageId,
      items => items.length === 2 && items[1].body === 'two',
    );
    await openEditor(page, firstId);
    // The edit of the second item ends with a save of its own, which closes its editor after
    // the answer. Without this wait, that save could be counted with the writes of the Delete
    // (#1500)
    await expect(editorOf(page, second.id)).toHaveCount(0);
    const writes: unknown[] = [];
    page.on('request', r => {
      if (r.method() !== 'GET')
        writes.push([
          `${r.method()} ${new URL(r.url()).pathname}`,
          r.postDataJSON(),
        ]);
    });

    await page.keyboard.press('End');
    await page.keyboard.type('!');
    await page.keyboard.press('Delete');

    await server.itemsSettled(
      pageId,
      items => items.length === 1 && items[0].body === 'one!two',
    );
    await page.waitForTimeout(600);
    expect(writes).toEqual([
      ['POST /api/items/transcluded', { itemIds: [second.id] }],
      [
        'POST /api/items/batch',
        {
          ops: [
            { op: 'update', id: firstId, body: 'one!two' },
            { op: 'delete', id: second.id },
          ],
        },
      ],
    ]);
  });

  // 先頭でのBackspaceのすぐ後に打った文字は、2つの文のつなぎ目に入る。
  test('text typed right after Backspace at the start goes in where the two texts meet', async ({
    page,
  }) => {
    await openFirstEditor(page);
    await page.keyboard.type('one');
    await page.keyboard.press('Enter');
    await page.keyboard.type('two');
    await server.itemsSettled(
      pageId,
      items => items.length === 2 && items[1].body === 'two',
    );

    // No pause between the keys: the answer of the server is not there yet when the text arrives
    await page.keyboard.press('Home');
    await page.keyboard.press('Backspace');
    await page.keyboard.type('-and-');

    const items = await server.itemsSettled(
      pageId,
      items => items.length === 1 && items[0].body.length === 11,
    );
    expect(items[0].body).toBe('one-and-two');
    expect(await shownBodies(page)).toEqual(['one-and-two']);
  });

  // 末尾でのDeleteのすぐ後に打った文字は、2つの文のつなぎ目に入る。
  test('text typed right after Delete at the end goes in where the two texts meet', async ({
    page,
  }) => {
    const firstId = await openFirstEditor(page);
    await page.keyboard.type('one');
    await page.keyboard.press('Enter');
    await page.keyboard.type('two');
    await server.itemsSettled(
      pageId,
      items => items.length === 2 && items[1].body === 'two',
    );
    await openEditor(page, firstId);

    await page.keyboard.press('End');
    await page.keyboard.press('Delete');
    await page.keyboard.type('-and-');

    const items = await server.itemsSettled(
      pageId,
      items => items.length === 1 && items[0].body.length === 11,
    );
    expect(items[0].body).toBe('one-and-two');
    expect(await shownBodies(page)).toEqual(['one-and-two']);
  });

  // つないだ後のCtrl+Zは、画面でもサーバーでも、2つの項目を戻す。
  test('Ctrl+Z after a join brings both items back, on the screen and on the server', async ({
    page,
  }) => {
    await openFirstEditor(page);
    await page.keyboard.type('one');
    await page.keyboard.press('Enter');
    await page.keyboard.type('two');
    await server.itemsSettled(
      pageId,
      items => items.length === 2 && items[1].body === 'two',
    );
    await page.keyboard.press('Home');
    await page.keyboard.press('Backspace');
    await server.itemsSettled(
      pageId,
      items => items.length === 1 && items[0].body === 'onetwo',
    );
    await expect.poll(() => shownBodies(page)).toEqual(['onetwo']);

    await page.keyboard.press('Control+z');

    const items = await server.itemsSettled(
      pageId,
      items => items.length === 2,
    );
    expect(items.map(i => i.body)).toEqual(['one', 'two']);
    await expect.poll(() => shownBodies(page)).toEqual(['one', 'two']);
  });

  // Ctrl+Zは、Enterの分割を取り消す。
  test('Ctrl+Z takes back the split', async ({ page }) => {
    await openFirstEditor(page);
    await page.keyboard.type('keep');
    await page.keyboard.press('Enter');
    await server.itemsSettled(pageId, items => items.length === 2);
    // The server is ahead of the screen: nothing can be taken back before the split is shown
    await expect.poll(() => shownBodies(page)).toEqual(['keep', '']);

    await page.keyboard.press('Control+z');

    const items = await server.itemsSettled(
      pageId,
      items => items.length === 1,
    );
    expect(items[0].body).toBe('keep');
  });
});
