import { Page, expect } from '@playwright/test';
import { Server, editorOf, openEditor, openPage, test } from './support';

// The keys between the edit of the page and the edit of an item (#1838): Down and Up on the
// page select the first and the last item seen, Up and Down move the selection, Enter edits the
// item at its cursor, and Escape in the editor selects the item edited.
test.describe('the keys between the edit of the page and of an item', () => {
  let server: Server;

  test.beforeEach(async ({ request }) => {
    server = new Server(request);
  });

  /** A page with more items than a few screens hold, opened in the app. */
  async function longPage(page: Page) {
    const doc = await server.newDocPage('edit-modes');
    const lines = Array.from({ length: 80 }, (_, i) => `line ${i}`);
    const items = await server.fill(doc.id, lines);
    await openPage(page, doc.title);
    return { doc, items };
  }

  /** The ids of the selected items, in the order of the page. */
  const selected = (page: Page) =>
    page
      .locator('app-outline-item .outline-item.selected')
      .evaluateAll(els => els.map(e => e.id));

  /** The first and the last item that the list shows, at least in part. */
  const seen = (page: Page) =>
    page.evaluate(() => {
      const list = document.querySelector('cdk-virtual-scroll-viewport');
      if (list === null) {
        return [];
      }
      const { top, bottom } = list.getBoundingClientRect();
      const ids = [...document.querySelectorAll('.outline-row')]
        .filter(row => {
          const box = row.getBoundingClientRect();
          return box.bottom > top && box.top < bottom;
        })
        .map(row => (row as HTMLElement).dataset.rowId ?? '');
      return [ids[0], ids[ids.length - 1]];
    });

  /** Whether the item is seen whole in the list. */
  const seenWhole = (page: Page, itemId: string) =>
    page.evaluate(id => {
      const list = document.querySelector('cdk-virtual-scroll-viewport');
      const item = document.getElementById(id);
      if (list === null || item === null) {
        return false;
      }
      const shown = list.getBoundingClientRect();
      const box = item.getBoundingClientRect();
      return box.top >= shown.top && box.bottom <= shown.bottom;
    }, itemId);

  // クリックせずに↓を押すと、見えている一番上の項目が選ばれる。
  test('Down with no click selects the first item seen', async ({ page }) => {
    const { items } = await longPage(page);

    await page.keyboard.press('ArrowDown');

    await expect.poll(() => selected(page)).toEqual([items[0].id]);
  });

  // スクロールしたあとの↓は見えている一番上の項目を、↑は一番下の項目を選ぶ。
  test('after a scroll, Down selects the first item seen and Up the last', async ({
    page,
  }) => {
    await longPage(page);
    const list = page.locator('cdk-virtual-scroll-viewport');
    await page.keyboard.press('PageDown');
    await expect
      .poll(() => list.evaluate(el => el.scrollTop))
      .toBeGreaterThan(0);

    const [first] = await seen(page);
    await page.keyboard.press('ArrowDown');
    await expect.poll(() => selected(page)).toEqual([first]);

    await page.keyboard.press('Escape');
    await expect.poll(() => selected(page)).toEqual([]);
    const [, last] = await seen(page);
    await page.keyboard.press('ArrowUp');
    await expect.poll(() => selected(page)).toEqual([last]);
  });

  // ↓を続けて押して選択カーソルが画面の下へ出ると、その項目が見える所までスクロールする。
  test('Down past the bottom of the screen scrolls the selected item into it', async ({
    page,
  }) => {
    const { items } = await longPage(page);
    await page.keyboard.press('ArrowDown');
    await expect.poll(() => selected(page)).toEqual([items[0].id]);

    for (let i = 0; i < 40; i++) {
      await page.keyboard.press('ArrowDown');
    }

    await expect.poll(() => selected(page)).toEqual([items[40].id]);
    await expect.poll(() => seenWhole(page, items[40].id)).toBe(true);
  });

  // 選んだ項目のEnterで編集に入り、打った文字は本文の末尾に入って保存される。
  test('Enter edits the selected item, and what is typed goes to the end and is saved', async ({
    page,
  }) => {
    const { doc, items } = await longPage(page);
    await page.keyboard.press('ArrowDown');
    await expect.poll(() => selected(page)).toEqual([items[0].id]);

    await page.keyboard.press('Enter');
    await expect(editorOf(page, items[0].id)).toBeFocused();
    await page.keyboard.type('X');

    await server.itemsSettled(doc.id, stored =>
      stored.some(i => i.id === items[0].id && i.body === 'line 0X'),
    );
    await expect.poll(() => selected(page)).toEqual([]);
  });

  // 編集中のEscで選択に戻り、続く↓とEnterで、次の項目を編集できる。
  test('Escape goes back to the selection, and Down and Enter edit the next item', async ({
    page,
  }) => {
    const { doc, items } = await longPage(page);
    await openEditor(page, items[0].id);

    await page.keyboard.press('Escape');
    await expect(editorOf(page, items[0].id)).toHaveCount(0);
    await expect.poll(() => selected(page)).toEqual([items[0].id]);
    await page.keyboard.press('ArrowDown');
    await expect.poll(() => selected(page)).toEqual([items[1].id]);
    await page.keyboard.press('Enter');
    await expect(editorOf(page, items[1].id)).toBeFocused();
    await page.keyboard.type('Y');

    await server.itemsSettled(doc.id, stored =>
      stored.some(i => i.id === items[1].id && i.body === 'line 1Y'),
    );
  });

  // ページ名の候補が出ているときのEscは、候補だけを閉じ、編集は続く。次のEscで、項目が選ばれる。
  test('Escape with page names offered only closes them, and the next one selects the item', async ({
    page,
  }) => {
    const other = await server.newDocPage('edit-modes-name');
    const { items } = await longPage(page);
    await openEditor(page, items[0].id);
    await page.keyboard.type(` [[${other.title.slice(0, 12)}`);
    await expect(page.locator('.wiki-suggestions')).toBeVisible();

    await page.keyboard.press('Escape');
    await expect(page.locator('.wiki-suggestions')).toHaveCount(0);
    await expect(editorOf(page, items[0].id)).toBeFocused();
    expect(await selected(page)).toEqual([]);

    await page.keyboard.press('Escape');
    await expect.poll(() => selected(page)).toEqual([items[0].id]);
  });

  // 選択したまま / で検索欄へ移っても、検索欄で打ったキーは選択を動かさず、選んだ項目を消さない。
  test('keys typed in the search field neither move nor delete the selection', async ({
    page,
  }) => {
    const { doc, items } = await longPage(page);
    await page.keyboard.press('ArrowDown');
    await expect.poll(() => selected(page)).toEqual([items[0].id]);

    await page.keyboard.press('/');
    await expect(page.locator('.search-input')).toBeFocused();
    await page.keyboard.type('li');
    await page.keyboard.press('Backspace');
    await page.keyboard.press('ArrowDown');

    expect(await selected(page)).toEqual([items[0].id]);
    const stored = await server.itemsSettled(doc.id, all => all.length === 80);
    expect(stored[0].id).toBe(items[0].id);
  });

  // 本文から別の項目までドラッグして離すと、そのあとのクリックでは選択は解けない。
  test('a drag from a body to another item leaves the selection after the button is let go', async ({
    page,
  }) => {
    const { items } = await longPage(page);
    const from = await page
      .locator(`[id="${items[0].id}"] app-item-view > .item-content`)
      .boundingBox();
    const to = await page
      .locator(`[id="${items[2].id}"] app-item-view > .item-content`)
      .boundingBox();
    if (from === null || to === null) {
      throw new Error('the items are not drawn');
    }

    await page.mouse.move(from.x + 5, from.y + from.height / 2);
    await page.mouse.down();
    await page.mouse.move(to.x + 5, to.y + to.height / 2, { steps: 10 });
    await page.mouse.up();

    await expect
      .poll(() => selected(page))
      .toEqual([items[0].id, items[1].id, items[2].id]);
  });
});
