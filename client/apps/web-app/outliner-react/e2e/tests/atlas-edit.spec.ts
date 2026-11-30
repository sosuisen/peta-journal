import { Page, expect } from '@playwright/test';
import { Server, makeAtlas, openPage, test } from './support';
import { serverPort } from '../playwright.config';

const base = `http://localhost:${serverPort}`;

/** The point of the screen where a point of the canvas of the atlas lies, at its first view */
async function onScreen(
  page: Page,
  x: number,
  y: number,
): Promise<[number, number]> {
  const box = await page.locator('.atlas-canvas canvas').boundingBox();
  if (box === null) throw new Error('no canvas');
  return [box.x + box.width / 2 + x, box.y + box.height / 2 + y];
}

/** Right-clicks a point of the canvas and picks the first item of the menu drawn there */
async function firstOfMenu(page: Page, x: number, y: number): Promise<void> {
  await page.mouse.click(x, y, { button: 'right' });
  // The menu lies with its top left at the pointer; its first item is 30 high, after 4
  await page.mouse.click(x + 70, y + 19);
}

// カードのEditは、項目の本文をMarkdownのまま複数行の入力に出し、OKで書いたものを本文にする。キャンバスのAdd Cardは、書いたものを本文に、右クリックした点にカードを作る。Previewのタブは、書いたものをページの本文と同じに描く。
test.describe('Edit and Add Card of the canvas', () => {
  test('Edit writes the Markdown into the body of the item, and Add Card makes an item at the point', async ({
    page,
    request,
  }) => {
    const server = new Server(request);
    const folder = await server.newDocPage('edit-card');
    const dir = `${folder.title}/`;
    // A page that a link of the new card names
    const target = await server.newDocPage('link-target');
    const atlas = await server.newDocIn(dir, 'sample-map');
    const [plain] = await server.fill(atlas.id, ['plain note']);
    const placed = await request.put(
      `${base}/api/items/${plain.id}/properties/atlas_bounds`,
      { data: { valueType: 'bounds', value: '0,0,0,40' } },
    );
    expect(placed.ok()).toBe(true);
    await openPage(page, `${dir}sample-map`);
    await makeAtlas(page);

    // Add Card where nothing is. The menu of the canvas needs no card to be drawn.
    const [ex, ey] = await onScreen(page, 0, 120);
    await firstOfMenu(page, ex, ey);
    const dialog = page.getByRole('dialog', { name: 'Add Card' });
    // Enter breaks the line; the Preview draws both lines as the page would
    await page.keyboard.type('a new card');
    await page.keyboard.press('Enter');
    await page.keyboard.type('**second** line');
    // A `[[` is closed as in the editor of a page, and the page names come to pick from
    await page.keyboard.press('Enter');
    await page.keyboard.type(`see [[${target.title.slice(0, 8)}`);
    await dialog
      .locator('.atlas-dialog-suggestion', { hasText: target.title })
      .click();
    await dialog.getByRole('tab', { name: 'Preview' }).click();
    const preview = dialog.locator('.atlas-dialog-preview .item-content');
    await expect(preview).toContainText('a new card');
    await expect(preview.locator('strong')).toHaveText('second');
    await expect(preview.locator('a[data-wikilink]')).toHaveText(target.title);
    await dialog.getByRole('button', { name: 'OK' }).click();
    const added = await server.itemsSettled(atlas.id, all => all.length === 2);

    // Edit of the plain card. The new card may still be drawing the cards anew; a right click
    // takes the card under it all the same. The cursor is at the end of its body.
    const [cx, cy] = await onScreen(page, 0, 0);
    await firstOfMenu(page, cx, cy);
    await expect(page.getByRole('dialog', { name: 'Edit' })).toBeVisible();
    await page.keyboard.type(' more');
    await page.keyboard.press('Control+Enter');
    const edited = await server.itemsSettled(
      atlas.id,
      all => all[0]?.body !== 'plain note',
    );

    // The middle of the canvas may fall between two pixels of the screen
    const place = (bounds: unknown) => {
      const [x, y, width, height] = String(bounds).split(',').map(Number);
      return [Math.abs(x) <= 1 ? 0 : x, y, width, height];
    };
    expect(
      added.map(i => [i.level, i.body, place(i.properties.atlas_bounds)]),
    ).toEqual([
      [1, 'plain note', [0, 0, 0, 40]],
      [
        1,
        `a new card\n**second** line\nsee [[${target.title}]]`,
        [0, 120, 0, 40],
      ],
    ]);
    expect(edited.map(i => i.body)).toEqual([
      'plain note more',
      `a new card\n**second** line\nsee [[${target.title}]]`,
    ]);
  });

  // 新しいノーマルカードは白で、色は保存されない。カードのEditのダイアログで色を選ぶと、その色が項目のatlas_colorに保存され、カードがその色で描かれる。もう一度開いたEditは、その色に印を付けている。
  test('a new plain card is white, and a color picked in its Edit is stored and drawn', async ({
    page,
    request,
  }) => {
    const server = new Server(request);
    const folder = await server.newDocPage('color-card');
    const dir = `${folder.title}/`;
    const atlas = await server.newDocIn(dir, 'sample-map');
    await openPage(page, `${dir}sample-map`);
    await makeAtlas(page);
    const at = await onScreen(page, 0, 0);
    const colors = () => page.getByRole('radiogroup', { name: 'Color' });
    const checked = () => colors().getByRole('radio', { checked: true });

    // Add Card offers the nine colors, white picked
    await firstOfMenu(page, ...at);
    await expect(colors().getByRole('radio')).toHaveCount(9);
    await expect(checked()).toHaveAccessibleName('White');
    await page.keyboard.type('a plain note of some length');
    await page.keyboard.press('Control+Enter');
    const added = await server.itemsSettled(atlas.id, all =>
      all.some(i => i.body !== ''),
    );
    await expect.poll(() => pixels(page, at, WHITE)).toBeGreaterThan(FILLED);
    const whiteBefore = await pixels(page, at, WHITE);
    const redBefore = await pixels(page, at, RED);

    // The Edit of the card starts at its color; the arrow keys pick as in any group of radios
    await firstOfMenu(page, ...at);
    await expect(page.getByRole('dialog', { name: 'Edit' })).toBeVisible();
    await expect(checked()).toHaveAccessibleName('White');
    await colors().getByRole('radio', { name: 'Red' }).check();
    await page.getByRole('button', { name: 'OK' }).click();
    const colored = await server.itemsSettled(atlas.id, all =>
      all.some(i => i.properties.atlas_color !== undefined),
    );
    await expect.poll(() => pixels(page, at, RED)).toBeGreaterThan(FILLED);
    const whiteAfter = await pixels(page, at, WHITE);

    await firstOfMenu(page, ...at);
    await expect(checked()).toHaveAccessibleName('Red');
    await page.keyboard.press('Escape');

    const card = (items: typeof added) => items.find(i => i.body !== '');
    expect(card(added)?.properties.atlas_color).toBeUndefined();
    expect(card(colored)?.properties.atlas_color).toBe(RED);
    expect(card(colored)?.body).toBe('a plain note of some length');
    expect(redBefore).toBe(0);
    // The white that stays is the edge of the letters
    expect(whiteAfter).toBeLessThan(whiteBefore - FILLED);
  });
});

const WHITE = '#FFFFFF';
const RED = '#FFCAC4';
/** More pixels than the edges of the letters of a card take in the box that `pixels` counts */
const FILLED = 600;

/**
 * How many pixels of the screen have the color (`#RRGGBB`) in a box of 80 by 30 around a point:
 * the inside of a card of one line there. The canvas is WebGL, whose pixels a page cannot read
 * back after the frame, so a screenshot is counted.
 */
async function pixels(
  page: Page,
  [x, y]: [number, number],
  color: string,
): Promise<number> {
  const shot = await page.screenshot({
    clip: { x: x - 40, y: y - 15, width: 80, height: 30 },
  });
  return page.evaluate(
    async ([png, wanted]) => {
      const bytes = Uint8Array.from(atob(png), c => c.charCodeAt(0));
      const image = await createImageBitmap(
        new Blob([bytes], { type: 'image/png' }),
      );
      const canvas = new OffscreenCanvas(image.width, image.height);
      const context = canvas.getContext('2d');
      if (context === null) throw new Error('no 2d context');
      context.drawImage(image, 0, 0);
      const { data } = context.getImageData(0, 0, image.width, image.height);
      const rgb = [1, 3, 5].map(i => parseInt(wanted.slice(i, i + 2), 16));
      let count = 0;
      for (let i = 0; i < data.length; i += 4) {
        // The colors of a screenshot may be off by one
        if (rgb.every((c, k) => Math.abs(data[i + k] - c) <= 1)) count += 1;
      }
      return count;
    },
    [shot.toString('base64'), color],
  );
}
