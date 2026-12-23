import { expect, type Page } from '@playwright/test';
import { Server, editorOf, openEditor, openPage, test } from './support';

/** Drops a small file on the editor, the way the browser hands over a file of the desktop. */
async function dropFile(
  page: Page,
  itemId: string,
  name: string,
  type: string,
): Promise<void> {
  await editorOf(page, itemId).evaluate(
    (el, [fileName, fileType]) => {
      const data = new DataTransfer();
      data.items.add(new File(['sample'], fileName, { type: fileType }));
      const box = el.getBoundingClientRect();
      el.dispatchEvent(
        new DragEvent('drop', {
          dataTransfer: data,
          clientX: box.left + 2,
          clientY: box.top + 2,
          bubbles: true,
          cancelable: true,
        }),
      );
    },
    [name, type],
  );
}

test.describe('dropping a file that is no image', () => {
  // 編集欄に落としたPDFは、アップロードされ、画像のリンクではなく、ふつうのリンクが本文に入る。
  test('a PDF is uploaded and a plain link to it goes into the body', async ({
    page,
    request,
  }) => {
    const server = new Server(request);
    const p = await server.newDocPage('file-drop');
    const [a] = await server.fill(p.id, ['abcd']);
    await openPage(page, p.title);
    await openEditor(page, a.id);

    await dropFile(page, a.id, 'sample.pdf', 'application/pdf');

    // The text is the name the file came with. The file is saved under an HMTID (ADR 022)
    const link = /\[sample\.pdf\]\(\.\.\/assets\/\d{14}_[0-9A-Z]{7}\.pdf\)/;
    const [dropped] = await server.itemsSettled(p.id, i =>
      link.test(i[0].body),
    );
    expect(dropped.body).not.toContain('![');
    expect(dropped.body.replace(link, '')).toBe('abcd');
    await expect(editorOf(page, a.id)).toHaveValue(dropped.body);
  });
});
