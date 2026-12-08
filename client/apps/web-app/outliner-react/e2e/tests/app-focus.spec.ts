import { expect } from '@playwright/test';
import { Server, editorOf, openEditor, openPage, test } from './support';

// The window loses the focus while an item is edited, and gets it again: the same item is
// edited again, with the cursor where it was (#1829).
//
// The blur and the focus of the window are made by the test. Playwright's Chromium sends no real
// ones: with the focus emulation of CDP turned off (`Emulation.setFocusEmulationEnabled`), a
// page that another page of the context hides keeps the focus of its field, and
// `document.hasFocus()` stays true (tried on 2026-12-09).
test.describe('the focus of the window', () => {
  let server: Server;

  test.beforeEach(async ({ request }) => {
    server = new Server(request);
  });

  // 編集中にほかの窓へ移って戻ると、同じ項目が元のカーソルの位置で編集中に戻り、続けて打った文字がその位置に入って保存される。
  test('the edit comes back with its cursor when the window gets the focus again', async ({
    page,
  }) => {
    const doc = await server.newDocPage('app-focus');
    const [item] = await server.fill(doc.id, ['hello world']);
    await openPage(page, doc.title);
    await openEditor(page, item.id);
    const editor = editorOf(page, item.id);
    await page.keyboard.press('End');
    await page.keyboard.type('!');
    await editor.evaluate((el: HTMLTextAreaElement) =>
      el.setSelectionRange(5, 5),
    );

    // As a browser tells it: the field loses the focus while the page has none, then the window
    await page.evaluate(() => {
      document.hasFocus = () => false;
      (document.activeElement as HTMLElement).blur();
      window.dispatchEvent(new FocusEvent('blur'));
    });
    await expect(editor).toHaveCount(0);
    await server.itemsSettled(doc.id, items =>
      items.some(i => i.body === 'hello world!'),
    );
    await page.evaluate(() => {
      Reflect.deleteProperty(document, 'hasFocus');
      window.dispatchEvent(new FocusEvent('focus'));
    });

    await expect(editor).toBeFocused();
    expect(
      await editor.evaluate((el: HTMLTextAreaElement) => el.selectionStart),
    ).toBe(5);
    await page.keyboard.type('X');
    await server.itemsSettled(doc.id, items =>
      items.some(i => i.body === 'helloX world!'),
    );
  });
});
