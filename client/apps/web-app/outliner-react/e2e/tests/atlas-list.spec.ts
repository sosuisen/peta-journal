import { APIRequestContext, Page, expect } from '@playwright/test';
import { Server, StoredItem, makeAtlas, openPage, test } from './support';
import { serverPort } from '../playwright.config';

// A card dragged from the list beside the canvas, Pages or Not on Atlas, and let go on the
// canvas: without keys it is placed, with Ctrl on a card it becomes its sibling, and with
// Shift and Ctrl on a card it goes under that card (ADR 053, #1310)

const base = `http://localhost:${serverPort}`;

/** The point of the page at a point of the canvas, at its first view */
async function onCanvas(
  page: Page,
  x: number,
  y: number,
): Promise<[number, number]> {
  const box = await page.locator('.atlas-canvas canvas').boundingBox();
  if (box === null) throw new Error('no canvas');
  return [box.x + box.width / 2 + x, box.y + box.height / 2 + y];
}

/**
 * Drags the card of the list of that label to a point of the page, with `keys` held from the
 * press and `later` pressed once the drag has started, all let go after the drop
 */
async function dragFromList(
  page: Page,
  label: string,
  [x, y]: [number, number],
  keys: string[] = [],
  later: string[] = [],
): Promise<void> {
  const from = await page
    .locator('.atlas-unplaced .atlas-card', { hasText: label })
    .boundingBox();
  if (from === null) throw new Error(`no ${label} in the list`);
  for (const key of keys) {
    await page.keyboard.down(key);
  }
  await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2);
  await page.mouse.down();
  await page.mouse.move(x - 20, y - 10, { steps: 5 });
  for (const key of later) {
    await page.keyboard.down(key);
  }
  await page.mouse.move(x, y, { steps: 5 });
  await page.mouse.up();
  for (const key of [...keys, ...later].reverse()) {
    await page.keyboard.up(key);
  }
}

/**
 * An atlas in a folder of its own, with a card `placed` at the middle of the canvas, an item
 * `loose` that waits under Not on Atlas, and a page `other` of the folder under Pages
 */
async function atlasWithList(
  page: Page,
  server: Server,
  request: APIRequestContext,
) {
  const folder = await server.newDocPage('list-drop');
  const dir = `${folder.title}/`;
  const atlas = await server.newDocIn(dir, 'sample-map');
  await server.newDocIn(dir, 'other');
  const [placed] = await server.fill(atlas.id, ['placed', 'loose']);
  const put = await request.put(
    `${base}/api/items/${placed.id}/properties/atlas_bounds`,
    { data: { valueType: 'bounds', value: '0,0,0,40' } },
  );
  expect(put.ok()).toBe(true);
  await openPage(page, `${dir}sample-map`);
  await makeAtlas(page);
  await expect(
    page.locator('.atlas-unplaced .atlas-card', { hasText: 'loose' }),
  ).toBeVisible();
  await expect(
    page.locator('.atlas-unplaced .atlas-card', { hasText: 'other' }),
  ).toBeVisible();
  return atlas;
}

const byBody = (items: StoredItem[], text: string) =>
  items.find(i => i.body.includes(text));

test.describe('a card dragged from the list beside the canvas', () => {
  // キーを押さずに離すと、その点に置かれ、親は変わらない
  test('let go without keys is placed at that point, under no item', async ({
    page,
    request,
  }) => {
    const server = new Server(request);
    const atlas = await atlasWithList(page, server, request);
    await dragFromList(page, 'loose', await onCanvas(page, 150, 100));
    const items = await server.itemsSettled(
      atlas.id,
      all => byBody(all, 'loose')?.properties.atlas_bounds !== undefined,
    );
    expect(byBody(items, 'loose')?.level).toBe(1);
  });

  // ShiftとCtrlでカードの上に離すと、そのカードの子になる
  test('let go with Shift and Ctrl on a card goes under that card', async ({
    page,
    request,
  }) => {
    const server = new Server(request);
    const atlas = await atlasWithList(page, server, request);
    // Shift is pressed once the drag has started: held from the press, it starts no drag here
    await dragFromList(
      page,
      'loose',
      await onCanvas(page, 0, 0),
      ['Control'],
      ['Shift'],
    );
    const items = await server.itemsSettled(
      atlas.id,
      all => byBody(all, 'loose')?.level === 2,
    );
    const placed = items.indexOf(byBody(items, 'placed') as StoredItem);
    expect(items[placed].level).toBe(1);
    expect(items[placed + 1].body).toContain('loose');
  });

  // Pagesのページは、Ctrlでカードの上に離すと、そのカードと新しいグループになる
  test('a page let go with Ctrl on a card becomes its sibling in a new group', async ({
    page,
    request,
  }) => {
    const server = new Server(request);
    const atlas = await atlasWithList(page, server, request);
    await dragFromList(page, 'other', await onCanvas(page, 0, 0), ['Control']);
    const items = await server.itemsSettled(
      atlas.id,
      all =>
        byBody(all, 'placed')?.level === 2 &&
        byBody(all, 'other') !== undefined,
    );
    const placed = items.indexOf(byBody(items, 'placed') as StoredItem);
    const parent = items
      .slice(0, placed)
      .reverse()
      .find(i => i.level === 1);
    expect(parent?.body).toBe('');
    expect(byBody(items, 'other')?.level).toBe(2);
  });
});
