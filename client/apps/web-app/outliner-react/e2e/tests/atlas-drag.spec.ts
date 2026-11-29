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

/** Drags with the left button from one point of the screen to another, as a hand does */
async function drag(
  page: Page,
  [x, y]: [number, number],
  [toX, toY]: [number, number],
): Promise<void> {
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(toX, toY, { steps: 10 });
  await page.mouse.up();
}

/** The x and y of `atlas_bounds` */
const placeOf = (bounds: unknown): [number, number] => {
  const [x, y] = String(bounds).split(',').map(Number);
  return [x, y];
};

// Ctrl+Shiftで、文字だけのカードを別の文字だけのカードの下に入れ、子が1つのグループにする。その子をドラッグしても、親の`atlas_bounds`は変わらない。変わるのは子の、親からの相対の位置だけである
// Why: a group of one child once looked as if the drag moved its item, as its blob went with the
// child (#1316). The blob is checked in atlas-canvas.spec.ts; this checks what is saved.
test('a card put under another with Ctrl and Shift, dragged alone in its group, changes its own place and not that of its parent', async ({
  page,
  request,
}) => {
  const server = new Server(request);
  const folder = await server.newDocPage('atlas-drag');
  const dir = `${folder.title}/`;
  const atlas = await server.newDocIn(dir, 'sample-map');
  const [parent, child] = await server.fill(atlas.id, [
    'sample parent',
    'sample child',
  ]);
  for (const [item, bounds] of [
    [parent, '0,0,0,40'],
    [child, '0,150,0,40'],
  ] as const) {
    const placed = await request.put(
      `${base}/api/items/${item.id}/properties/atlas_bounds`,
      { data: { valueType: 'bounds', value: bounds } },
    );
    expect(placed.ok()).toBe(true);
  }
  await openPage(page, `${dir}sample-map`);
  await makeAtlas(page);
  await page.keyboard.down('Control');
  await page.keyboard.down('Shift');
  await drag(page, await onScreen(page, 0, 150), await onScreen(page, 0, 0));
  await page.keyboard.up('Shift');
  await page.keyboard.up('Control');
  const grouped = await server.itemsSettled(
    atlas.id,
    all => all[1]?.level === 2,
  );
  const parentBounds = grouped[0].properties.atlas_bounds;
  const [rx, ry] = placeOf(grouped[1].properties.atlas_bounds);
  const [px, py] = placeOf(parentBounds);

  // The child lies at the place of its parent, moved by its own bounds
  await drag(
    page,
    await onScreen(page, px + rx, py + ry),
    await onScreen(page, px + rx + 60, py + ry + 30),
  );

  const moved = await server.itemsSettled(
    atlas.id,
    all =>
      all[0]?.properties.atlas_bounds !== parentBounds ||
      placeOf(all[1]?.properties.atlas_bounds).join() !== [rx, ry].join(),
  );
  expect(moved.map(i => [i.level, i.body])).toEqual([
    [1, 'sample parent'],
    [2, 'sample child'],
  ]);
  expect(moved[0].properties.atlas_bounds).toBe(parentBounds);
  // The middle of the canvas may fall between two pixels of the screen
  const [cx, cy] = placeOf(moved[1].properties.atlas_bounds);
  expect([
    Math.abs(cx - (rx + 60)) <= 1,
    Math.abs(cy - (ry + 30)) <= 1,
  ]).toEqual([true, true]);
});
