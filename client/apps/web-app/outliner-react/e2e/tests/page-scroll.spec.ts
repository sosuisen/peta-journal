import { Page, expect } from '@playwright/test';
import { Server, editorOf, openEditor, openPage, test } from './support';

// PageDown and PageUp scroll the outline by its shown height, and with Shift by half of it. An
// item that is edited stays edited, with its cursor, even when it leaves the screen (#1836).
test.describe('the scroll of the page by PageDown and PageUp', () => {
  let server: Server;

  test.beforeEach(async ({ request }) => {
    server = new Server(request);
  });

  /** A page with more items than a few screens hold, opened in the app. */
  async function longPage(page: Page) {
    const doc = await server.newDocPage('page-scroll');
    const lines = [
      'hello world',
      ...Array.from({ length: 119 }, (_, i) => `line ${i}`),
    ];
    const [first] = await server.fill(doc.id, lines);
    await openPage(page, doc.title);
    const list = page.locator('cdk-virtual-scroll-viewport');
    const height = await list.evaluate(el => el.clientHeight);
    const top = () => list.evaluate(el => el.scrollTop);
    /** Presses `key` and waits until the list is `expected` pixels down, give or take one. */
    const pressedTo = async (key: string, expected: number) => {
      await page.keyboard.press(key);
      await expect
        .poll(async () => Math.abs((await top()) - expected) <= 1)
        .toBe(true);
    };
    return { doc, first, height, top, pressedTo };
  }

  // 編集中に押すと、1画面ぶん、Shiftと一緒なら半画面ぶんスクロールし、編集中の項目はカーソルの位置のまま編集が続く。続けて打った文字は、その項目に入って保存される。
  test('while an item is edited, the page scrolls and the edit goes on with its cursor', async ({
    page,
  }) => {
    const { doc, first, height, top, pressedTo } = await longPage(page);
    await openEditor(page, first.id);
    const editor = editorOf(page, first.id);
    await editor.evaluate((el: HTMLTextAreaElement) =>
      el.setSelectionRange(5, 5),
    );
    expect(await top()).toBe(0);

    await pressedTo('PageDown', height);
    await pressedTo('Shift+PageDown', height * 1.5);

    await expect(editor).toBeFocused();
    expect(
      await editor.evaluate((el: HTMLTextAreaElement) => [
        el.value,
        el.selectionStart,
        el.selectionEnd,
      ]),
    ).toEqual(['hello world', 5, 5]);

    await pressedTo('Shift+PageUp', height);
    await pressedTo('PageUp', 0);
    await pressedTo('PageDown', height);
    await page.keyboard.type('X');
    await server.itemsSettled(doc.id, items =>
      items.some(i => i.body === 'helloX world'),
    );
  });

  // どの項目も編集していないときも、同じだけスクロールする。
  test('with no item edited, the page scrolls by the same', async ({
    page,
  }) => {
    const { height, top, pressedTo } = await longPage(page);
    expect(await top()).toBe(0);

    await pressedTo('PageDown', height);
    await pressedTo('Shift+PageDown', height * 1.5);
    await pressedTo('Shift+PageUp', height);
    await pressedTo('PageUp', 0);

    await expect(page.locator('app-item-editor textarea')).toHaveCount(0);
  });
});
