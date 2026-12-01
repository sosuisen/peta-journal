import { Page, expect } from '@playwright/test';
import { test } from './atlas-coverage';
import {
  bubbleAt,
  calloutAt,
  calls,
  card,
  cardAt,
  callout,
  drag,
  drawScene,
  group,
  inArea,
  worldAt,
} from './atlas-alone';

// What a drag on the canvas asks of its page, by the keys held when it is let go (ADR 053):
// the canvas alone, with the pointer sent to what it draws (#1310).

// A group g of two cards a and b side by side, with its item above the canvas center; a card c
// in no group below them, and a callout k in no group at the top right
const g = group('g', 0, -60);
const scene = {
  cards: [card('a', -90, 0, [g]), card('b', 90, 0, [g]), card('c', 0, 120)],
  callouts: [callout('k', 200, -150)],
};

/** The point of the page between a and b: in the area of g, on no card */
const gap = (page: Page) => worldAt(page, 0, -60);

/** A point of the page where nothing is */
const empty = (page: Page) => worldAt(page, -250, 150);

/** The point `[dx, dy]` away from a point */
const by = ([x, y]: [number, number], dx: number, dy: number) =>
  [x + dx, y + dy] as [number, number];

test.beforeEach(async ({ page }) => {
  await drawScene(page, scene);
  expect(await inArea(page, 'g', await gap(page))).toBe(true);
  expect(await inArea(page, 'g', await empty(page))).toBe(false);
});

// キーを押さないドラッグは、位置だけを変える
test('a drag without keys changes only the place of the card', async ({
  page,
}) => {
  await drag(
    page,
    await cardAt(page, 'c'),
    by(await cardAt(page, 'c'), 40, -20),
  );
  expect(await calls(page)).toEqual([['place', 'c', 40, 100]]);
});

// キーを押さないドラッグは、カードを別のカードの上に離しても、グループを変えない
test('a drag without keys let go on another card only places it', async ({
  page,
}) => {
  await drag(page, await cardAt(page, 'c'), await cardAt(page, 'a'));
  const [[name, id]] = await calls(page);
  expect([name, id]).toEqual(['place', 'c']);
  expect(await calls(page)).toHaveLength(1);
});

// Ctrlでカードの上に離すと、そのカードと新しいグループになる
test('a card let go with Ctrl on a card becomes its sibling', async ({
  page,
}) => {
  await drag(page, await cardAt(page, 'c'), await cardAt(page, 'a'), [
    'Control',
  ]);
  const [[name, ids, target, places]] = await calls(page);
  expect([name, ids, target]).toEqual(['group', '["c"]', 'a']);
  expect(JSON.parse(places as string)).toEqual([{ id: 'c', x: -90, y: -60 }]);
  expect(await calls(page)).toHaveLength(1);
});

// Ctrlでblobの上に離すと、そのグループの子になる（兄弟になる）
test('a card let go with Ctrl in the area of a group goes under its item', async ({
  page,
}) => {
  await drag(page, await cardAt(page, 'c'), await gap(page), ['Control']);
  const [[name, ids, parent]] = await calls(page);
  expect([name, ids, parent]).toEqual(['move', '["c"]', 'g']);
  expect(await calls(page)).toHaveLength(1);
});

// Ctrlでグループの外に離すと、親から出る
test('a card let go with Ctrl outside its group leaves it', async ({
  page,
}) => {
  await drag(page, await cardAt(page, 'a'), await empty(page), ['Control']);
  const [[name, ids, places]] = await calls(page);
  expect([name, ids]).toEqual(['ungroup', '["a"]']);
  const [{ id }] = JSON.parse(places as string);
  expect(id).toBe('a');
  expect(await calls(page)).toHaveLength(1);
});

// Ctrlで自分のグループのblobの中に離すと、グループに残り、位置だけが変わる
test('a card let go with Ctrl in the area of its own group stays in it', async ({
  page,
}) => {
  await drag(
    page,
    await cardAt(page, 'a'),
    by(await cardAt(page, 'a'), 20, 0),
    ['Control'],
  );
  expect(await calls(page)).toEqual([['place', 'a', -70, -60]]);
});

// Shift+Ctrlでカードの上に離すと、そのカードの子になる
test('a card let go with Shift and Ctrl on a card goes under that card', async ({
  page,
}) => {
  await drag(page, await cardAt(page, 'c'), await cardAt(page, 'b'), [
    'Shift',
    'Control',
  ]);
  const [[name, ids, parent]] = await calls(page);
  expect([name, ids, parent]).toEqual(['move', '["c"]', 'b']);
  expect(await calls(page)).toHaveLength(1);
});

// Shift+Ctrlでblobの上に離しても、位置のほかは何も変わらない
test('a card let go with Shift and Ctrl in the area of a group is only placed', async ({
  page,
}) => {
  await drag(page, await cardAt(page, 'c'), await gap(page), [
    'Shift',
    'Control',
  ]);
  const [[name, id]] = await calls(page);
  expect([name, id]).toEqual(['place', 'c']);
  expect(await calls(page)).toHaveLength(1);
});

// グループは、blobを押してドラッグすると、子と一緒に動き、自分の位置だけが変わる
test('a group dragged by its area without keys changes only its own place', async ({
  page,
}) => {
  await drag(page, await gap(page), by(await gap(page), 50, 30));
  expect(await calls(page)).toEqual([['place', 'g', 50, -30]]);
  // Its cards moved with it, at the same places in it
  expect(await cardAt(page, 'a')).toEqual(
    by(await worldAt(page, -90, -60), 50, 30),
  );
});

// 子を持つ項目（グループ）も、Ctrlでカードの上に離すと、そのカードの兄弟になる
test('a group let go with Ctrl on a card becomes its sibling with all in it', async ({
  page,
}) => {
  const [gx, gy] = await gap(page);
  const [cx, cy] = await cardAt(page, 'c');
  // Pressed between its cards; the pointer stays there in the group as it moves
  await drag(page, [gx, gy], [cx, cy], ['Control']);
  const [[name, ids, target]] = await calls(page);
  expect([name, ids, target]).toEqual(['group', '["g"]', 'c']);
  expect(await calls(page)).toHaveLength(1);
});

// 自分のツリーには入らない: Ctrlで自分の場所に離したグループは、何にも入らない
test('a group let go with Ctrl over its own place goes into nothing', async ({
  page,
}) => {
  await drag(page, await gap(page), by(await gap(page), 10, 0), ['Control']);
  expect(await calls(page)).toEqual([['place', 'g', 10, -60]]);
});

// クリックは、グループの選択を外すだけで、何も頼まない
test('a click on the area of a group asks nothing', async ({ page }) => {
  await page.mouse.click(...(await gap(page)));
  expect(await calls(page)).toEqual([]);
});

// 吹き出しも、キーを押さないドラッグで、位置だけが変わる
test('a callout dragged without keys changes only its place', async ({
  page,
}) => {
  const at = await calloutAt(page, 'k');
  await drag(page, at, by(at, -30, 20));
  expect(await calls(page)).toEqual([['place', 'k', 170, -130]]);
});

// 吹き出しは、フキダシの文字の上からも、つかんで動かせる。カーソルはつかむ形である
test('a callout is dragged by the text of its bubble too, with the cursor to grab', async ({
  page,
}) => {
  const at = await bubbleAt(page, 'k');
  await page.mouse.move(...at);
  const cursor = await page.evaluate(
    () => (window as any).canvas.app.canvas.style.cursor,
  );
  await drag(page, at, by(at, -30, 20));
  expect(cursor).toBe('grab');
  expect(await calls(page)).toEqual([['place', 'k', 170, -130]]);
  expect(
    await page.evaluate(() => [...(window as any).canvas.selected]),
  ).toEqual(['k']);
});

// 吹き出しも、Ctrlでカードの上に離すと、そのカードの兄弟になる
test('a callout let go with Ctrl on a card becomes its sibling', async ({
  page,
}) => {
  await drag(page, await calloutAt(page, 'k'), await cardAt(page, 'c'), [
    'Control',
  ]);
  const [[name, ids, target]] = await calls(page);
  expect([name, ids, target]).toEqual(['group', '["k"]', 'c']);
});

// Ctrlのクリックで選んだカードと吹き出しは、一緒に動く
test('the cards and the callouts picked with Ctrl move together', async ({
  page,
}) => {
  await page.keyboard.down('Control');
  await page.mouse.click(...(await cardAt(page, 'c')));
  await page.mouse.click(...(await calloutAt(page, 'k')));
  await page.keyboard.up('Control');
  await drag(
    page,
    await cardAt(page, 'c'),
    by(await cardAt(page, 'c'), 10, 10),
  );
  expect(await calls(page)).toEqual([
    ['place', 'c', 10, 130],
    ['place', 'k', 210, -140],
  ]);
});

// Ctrlのクリックをもう一度すると、選択から外れる
test('a second click with Ctrl takes a card out of the selection', async ({
  page,
}) => {
  await page.mouse.click(...(await cardAt(page, 'c')));
  await page.keyboard.down('Control');
  await page.mouse.click(...(await cardAt(page, 'a')));
  await page.mouse.click(...(await cardAt(page, 'a')));
  await page.keyboard.up('Control');
  expect(
    await page.evaluate(() => [...(window as any).canvas.selected]),
  ).toEqual(['c']);
});

// 止めたままキーを押すと、離したときの動きが変わり、それが見える
test('a key pressed while the pointer rests changes what the drop does', async ({
  page,
}) => {
  const frameOfA = () =>
    page.evaluate(() => {
      const view = (window as any).canvas
        .cardViews()
        .find((v: any) => v.cardData.id === 'a');
      return view.cardFrame.visible;
    });
  const [fx, fy] = await cardAt(page, 'c');
  const [tx, ty] = await cardAt(page, 'a');
  await page.mouse.move(fx, fy);
  await page.mouse.down();
  await page.mouse.move(tx, ty, { steps: 6 });
  expect(await frameOfA()).toBe(false);
  await page.keyboard.down('Control');
  expect(await frameOfA()).toBe(true);
  await page.keyboard.up('Control');
  expect(await frameOfA()).toBe(false);
  await page.keyboard.down('Control');
  await page.mouse.up();
  await page.keyboard.up('Control');
  const [[name, , target]] = await calls(page);
  expect([name, target]).toEqual(['group', 'a']);
});
