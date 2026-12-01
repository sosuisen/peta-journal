import { Page, expect } from '@playwright/test';
import { test } from './atlas-coverage';
import {
  Scene,
  bubbleAt,
  calloutAt,
  calls,
  card,
  cardAt,
  callout,
  clickMenu,
  drag,
  drawScene,
  group,
  menuItems,
  worldAt,
} from './atlas-alone';

// The view of the canvas: the wheel, the hand tool and two fingers, the scale of what is
// selected, a canvas that is not editable, and the end of a canvas. The canvas alone, with the
// pointer sent to what it draws (#1310).

const site = {
  text: 'site',
  link: { kind: 'Web', url: 'https://example.com/' },
};
const page_ = { text: 'Notes', path: 'docs/Notes' };
const g = group('g', 0, -60, {
  links: [site],
  title: 'Title',
  opens: { path: 'docs/Title' },
});
const scene: Scene = {
  cards: [
    card('a', -90, 0, [g]),
    card('b', 90, 0, [g]),
    card('c', 0, 120),
    card('n', -200, 120, [], {
      html: '<p><a>Notes</a></p>',
      links: [page_],
      linkOnly: true,
    }),
    card('m', 200, 120, [], { masked: true, width: 60 }),
  ],
  callouts: [callout('k', 200, -150)],
};

const empty = (page: Page) => worldAt(page, -250, -150);

/** The zoom and the place of the origin of the cards on the page */
const view = (page: Page) =>
  page.evaluate(() => {
    const c = (window as any).canvas;
    return { zoom: c.zoom, x: c.world.x, y: c.world.y };
  });

/** The point of the canvas, counted as the cards are, under a point of the page */
const under = (page: Page, [x, y]: [number, number]) =>
  page.evaluate(
    ([x, y]) => {
      const p = (window as any).canvas.world.toLocal({ x, y });
      return [p.x, p.y];
    },
    [x, y],
  );

/** Whether the labels of the cards are drawn for the zoom of the view, as once it rests */
const sharp = (page: Page) =>
  page.evaluate(() => {
    const c = (window as any).canvas;
    return c
      .cardViews()
      .every((v: any) =>
        v.cardLabel.texts.every(
          (t: any) => t.resolution === c.textResolution(v.scale.x),
        ),
      );
  });

/**
 * The view the canvas kept, once the wheel or the fingers have rested: the labels are drawn for
 * the new zoom then, and the view was kept once and no more
 */
const keptView = async (page: Page) => {
  await expect.poll(() => sharp(page)).toBe(true);
  const kept = await calls(page, ['view']);
  expect(kept).toHaveLength(1);
  return kept[0];
};

/** Sends the touches of the fingers, each at its point of the page, to the canvas */
const fingers = async (page: Page) => {
  const cdp = await page.context().newCDPSession(page);
  return (type: string, points: [number, number][]) =>
    cdp.send('Input.dispatchTouchEvent', {
      type,
      touchPoints: points.map(([x, y], id) => ({ x, y, id })),
    });
};

// ホイールは、ポインターの下の点を動かさずに拡大し、止まったら視点を残す
test('the wheel zooms the view around the pointer, and keeps the view once it rests', async ({
  page,
}) => {
  await drawScene(page, scene);
  const at: [number, number] = [400, 300];
  const before = await under(page, at);
  await page.mouse.move(...at);
  await page.mouse.wheel(0, -100);
  const after = await under(page, at);
  expect(after[0]).toBeCloseTo(before[0], 0);
  expect(after[1]).toBeCloseTo(before[1], 0);
  const [, , , zoom] = await keptView(page);
  expect(zoom).toBeCloseTo(Math.exp(0.15), 5);
  expect((await view(page)).zoom).toBe(zoom);
});

// 拡大と縮小には、限りがある
test('the wheel zooms no further than the limits', async ({ page }) => {
  await drawScene(page, scene);
  await page.mouse.move(300, 200);
  for (let i = 0; i < 3; i++) {
    await page.mouse.wheel(0, -2000);
  }
  expect((await view(page)).zoom).toBe(5);
  for (let i = 0; i < 3; i++) {
    await page.mouse.wheel(0, 4000);
  }
  expect((await view(page)).zoom).toBe(0.1);
});

// 何もない所のドラッグは、視点を動かし、離したら視点を残す
test('a drag where nothing is moves the view, and keeps it once let go', async ({
  page,
}) => {
  await drawScene(page, scene);
  const from = await empty(page);
  await drag(page, from, [from[0] + 50, from[1] - 20]);
  expect(await calls(page, ['view'])).toEqual([['view', 50, -20, 1]]);
  expect(await view(page)).toEqual({ zoom: 1, x: 350, y: 180 });
  expect(await calls(page)).toEqual([]);
});

// 何もない所のクリックは、選択を外す
test('a click where nothing is lets go of the selection', async ({ page }) => {
  await drawScene(page, scene);
  await page.mouse.click(...(await cardAt(page, 'c')));
  await page.mouse.click(...(await empty(page)));
  expect(await page.evaluate(() => (window as any).canvas.selected.size)).toBe(
    0,
  );
});

// Ctrlとホイールは、選んだカードと吹き出しを拡大し、止まったら大きさを残す。視点は変わらない
test('the wheel with Ctrl scales what is selected, and keeps its scale once it rests', async ({
  page,
}) => {
  await drawScene(page, scene);
  await page.keyboard.down('Control');
  await page.mouse.click(...(await cardAt(page, 'c')));
  await page.mouse.click(...(await calloutAt(page, 'k')));
  await page.mouse.move(300, 200);
  await page.mouse.wheel(0, -100);
  await page.keyboard.up('Control');
  await expect.poll(async () => (await calls(page, ['scale'])).length).toBe(2);
  const scaled = await calls(page, ['scale']);
  expect(scaled.map(([, id]) => id)).toEqual(['c', 'k']);
  for (const [, , scale] of scaled) {
    expect(scale).toBeCloseTo(Math.exp(0.15), 5);
  }
  expect((await view(page)).zoom).toBe(1);
});

// 2本の指は、間の点を動かさずに拡大し、離したら視点を1回だけ残す
test('two fingers spread apart zoom the view around the point between them, and keep it once let go', async ({
  page,
}) => {
  await drawScene(page, scene);
  const before = await under(page, [300, 200]);
  const touch = await fingers(page);
  await touch('touchStart', [[200, 200]]);
  await touch('touchStart', [
    [200, 200],
    [400, 200],
  ]);
  await touch('touchMove', [
    [150, 200],
    [450, 200],
  ]);
  await touch('touchEnd', []);
  expect((await view(page)).zoom).toBeCloseTo(1.5, 5);
  const after = await under(page, [300, 200]);
  expect(after[0]).toBeCloseTo(before[0], 0);
  expect(after[1]).toBeCloseTo(before[1], 0);
  const [, , , zoom] = await keptView(page);
  expect(zoom).toBeCloseTo(1.5, 5);
});

// 指が途中で止まっても、離すまで視点を残さない
test('two fingers that rest on the canvas keep the view only once let go', async ({
  page,
}) => {
  await drawScene(page, scene);
  const touch = await fingers(page);
  await touch('touchStart', [[200, 200]]);
  await touch('touchStart', [
    [200, 200],
    [400, 200],
  ]);
  await touch('touchMove', [
    [150, 200],
    [450, 200],
  ]);
  // The fingers rest long enough for the labels to be drawn for the new zoom
  await expect.poll(() => sharp(page)).toBe(true);
  expect(await calls(page, ['view'])).toEqual([]);
  await touch('touchEnd', []);
  const [, , , zoom] = await keptView(page);
  expect(zoom).toBeCloseTo(1.5, 5);
});

// タイトルのクリックは、タイトルのリンクを開く
test('a click on the title of a group opens what its title links', async ({
  page,
}) => {
  await drawScene(page, scene);
  const at = await page.evaluate(() => {
    const area = (window as any).canvas
      .areas()
      .find((a: any) => a.label === 'g');
    const p = area.titleChars.children[2].toGlobal({ x: 0, y: 0 });
    return [Math.round(p.x), Math.round(p.y)] as [number, number];
  });
  await page.mouse.click(...at);
  expect(await calls(page)).toEqual([['open', 'docs/Title', false, false]]);
});

/** The scene on a canvas that is not editable, as a site draws it */
const readOnly: Scene = { ...scene, editable: false };

// 編集できない地図では、カードのドラッグも視点を動かし、何も置かない
test('on a canvas that is not editable a drag of a card moves the view', async ({
  page,
}) => {
  await drawScene(page, readOnly);
  const from = await cardAt(page, 'c');
  await drag(page, from, [from[0] + 30, from[1] + 10]);
  expect(await calls(page, ['view'])).toEqual([['view', 30, 10, 1]]);
  expect(await calls(page)).toEqual([]);
});

// 編集できない地図では、本文が1つのリンクだけのカードのクリックが、そのページを開く
test('on a canvas that is not editable a click on a card of one link opens it', async ({
  page,
}) => {
  await drawScene(page, readOnly);
  await page.mouse.click(...(await cardAt(page, 'n')));
  expect(await calls(page)).toEqual([['open', 'docs/Notes', false, false]]);
});

// 編集できない地図のカードのメニューは、View Textと本文のリンクであり、View Textは読むだけで開く
test('on a canvas that is not editable the menu of a card has View Text and its links', async ({
  page,
}) => {
  await drawScene(page, readOnly);
  await page.mouse.click(...(await cardAt(page, 'n')), { button: 'right' });
  expect(await menuItems(page)).toEqual(['View Text', 'Open Notes']);
  await clickMenu(page, 'View Text');
  expect(await calls(page)).toEqual([
    [
      'text',
      {
        name: 'View Text',
        id: 'n',
        text: 'body of n',
        side: null,
        color: null,
        mode: 'view',
        html: '<p><a>Notes</a></p>',
      },
    ],
  ]);
});

// 編集できない地図の吹き出しのメニューは、View Textであり、吹き出しの文を読むだけで開く
test('on a canvas that is not editable the menu of a callout has View Text, which opens its text to read', async ({
  page,
}) => {
  await drawScene(page, readOnly);
  await page.mouse.click(...(await calloutAt(page, 'k')), { button: 'right' });
  expect(await menuItems(page)).toEqual(['View Text']);
  await clickMenu(page, 'View Text');
  expect(await calls(page)).toEqual([
    [
      'text',
      {
        name: 'View Text',
        id: null,
        text: 'k',
        side: null,
        color: null,
        mode: 'view',
        html: '<p>k</p>',
      },
    ],
  ]);
});

// 編集できない地図では、吹き出しのフキダシの右クリックも、文字の上を含めて、View Textを出す
test('on a canvas that is not editable the bubble of a callout, over its text too, has View Text', async ({
  page,
}) => {
  await drawScene(page, readOnly);
  await page.mouse.click(...(await bubbleAt(page, 'k')), { button: 'right' });
  expect(await menuItems(page)).toEqual(['View Text']);
  await clickMenu(page, 'View Text');
  expect(await calls(page)).toEqual([
    [
      'text',
      {
        name: 'View Text',
        id: null,
        text: 'k',
        side: null,
        color: null,
        mode: 'view',
        html: '<p>k</p>',
      },
    ],
  ]);
});

// ダイアログを開けないページの、編集できない地図では、吹き出しにメニューがない
test('on a canvas that is not editable a callout has no menu when the page cannot open the dialog', async ({
  page,
}) => {
  await drawScene(page, readOnly);
  await page.evaluate(() => {
    (window as any).canvas.onText = undefined;
  });
  await page.mouse.click(...(await calloutAt(page, 'k')), { button: 'right' });
  expect(await menuItems(page)).toEqual([]);
});

// 編集できない地図でも、ラベルを隠したカードには、メニューがない
test('on a canvas that is not editable a card with a hidden label has no menu', async ({
  page,
}) => {
  await drawScene(page, readOnly);
  await page.mouse.click(...(await cardAt(page, 'm')), { button: 'right' });
  expect(await menuItems(page)).toEqual([]);
});

// 編集できない地図のグループのメニューは、項目の本文のリンクだけである
test('on a canvas that is not editable the menu of a group has only its links', async ({
  page,
}) => {
  await drawScene(page, readOnly);
  await page.mouse.click(...(await worldAt(page, 0, -60)), {
    button: 'right',
  });
  expect(await menuItems(page)).toEqual(['Open site']);
});

// 編集できない地図では、ブラウザーのメニューが開かない
test('on a canvas that is not editable the menu of the browser does not open', async ({
  page,
}) => {
  await drawScene(page, readOnly);
  const kept = await page.evaluate(() => {
    const event = new MouseEvent('contextmenu', { cancelable: true });
    (window as any).canvas.app.canvas.dispatchEvent(event);
    return event.defaultPrevented;
  });
  expect(kept).toBe(true);
});

// 終えた地図は、ページから消え、開いていたメニューも閉じる
test('a canvas that is destroyed leaves the page, its menu closed', async ({
  page,
}) => {
  await drawScene(page, scene);
  await page.mouse.click(...(await cardAt(page, 'c')), { button: 'right' });
  await page.evaluate(() => (window as any).canvas.destroy());
  expect(await page.locator('#host canvas').count()).toBe(0);
  expect(await page.evaluate(() => (window as any).canvas.menu)).toBeNull();
  // Keys and the wheel reach it no more
  await page.keyboard.press('Control');
  expect(await calls(page)).toEqual([]);
});
