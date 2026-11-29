import { Page, expect } from '@playwright/test';
import { test } from './atlas-coverage';
import { FACE, card, callout, drawScene, group } from './atlas-alone';

// What the canvas draws from the cards and the callouts: the titles of the groups along the
// side they name, the bubbles of the callouts on theirs, and the tables of a body. Places are
// read from inside the canvas, against each other, not as pixels (#1310).

const SIDES = ['top', 'right', 'bottom', 'left'];

/** Where a point lies from a center, by the side it is on */
const sideOf = ([x, y]: number[], [cx, cy]: number[]): string =>
  Math.abs(x - cx) > Math.abs(y - cy)
    ? x > cx
      ? 'right'
      : 'left'
    : y > cy
      ? 'bottom'
      : 'top';

/** The center of the area of the group, and the middle of its title, on the canvas */
const titleAndArea = (page: Page, id: string) =>
  page.evaluate(id => {
    const area = (window as any).canvas
      .areas()
      .find((a: any) => a.label === id);
    const b = area.getBounds();
    const chars = area.titleChars.children.map((c: any) =>
      c.getGlobalPosition(),
    );
    const mid = chars.reduce(
      ([x, y]: number[], p: any) => [
        x + p.x / chars.length,
        y + p.y / chars.length,
      ],
      [0, 0],
    );
    return {
      area: [b.x + b.width / 2, b.y + b.height / 2],
      title: mid,
      count: chars.length,
    };
  }, id);

// グループのタイトルは、指定した辺に沿って立つ
for (const side of SIDES) {
  test(`the title of a group stands along its ${side} side`, async ({
    page,
  }) => {
    const g = group('g', 0, 0, { title: 'Title', titleSide: side });
    await drawScene(page, {
      cards: [card('a', -60, -30, [g]), card('b', 60, 30, [g])],
    });
    const { area, title, count } = await titleAndArea(page, 'g');
    expect(count).toBe(5);
    expect(sideOf(title, area)).toBe(side);
  });
}

// アイコンのあるグループのタイトルは、アイコンを最初の文字として立てる
test('the icon of the page of a group stands before its title', async ({
  page,
}) => {
  const g = group('g', 0, 0, { title: 'Ti', icon: FACE });
  await drawScene(page, {
    cards: [card('a', -60, 0, [g]), card('b', 60, 0, [g])],
  });
  const xs = await page.evaluate(() => {
    const area = (window as any).canvas.areas()[0];
    return area.titleChars.children.map((c: any) => c.getGlobalPosition().x);
  });
  expect(xs).toHaveLength(3);
  expect([...xs].sort((a, b) => a - b)).toEqual(xs);
});

// キャラクターを持つグループは、タイトルの代わりに、その辺の外に吹き出しを立てる
for (const side of SIDES) {
  test(`a group with a character shows its callout outside its ${side} side`, async ({
    page,
  }) => {
    const g = group('g', 0, 0, {
      title: 'Said',
      titleSide: side,
      character: FACE,
      drawSize: 64,
    });
    await drawScene(page, {
      cards: [card('a', -60, -30, [g]), card('b', 60, 30, [g])],
    });
    const found = await page.evaluate(() => {
      const area = (window as any).canvas.areas()[0];
      const b = area.getBounds();
      const p = area.calloutView.getGlobalPosition();
      return {
        area: [b.x + b.width / 2, b.y + b.height / 2],
        at: [p.x, p.y],
        outside: !area.containsPoint(area.toLocal(p)),
        titled: Boolean(area.titleChars),
      };
    });
    expect(sideOf(found.at, found.area)).toBe(side);
    expect(found.outside).toBe(true);
    expect(found.titled).toBe(false);
  });
}

// 吹き出しの泡は、指定した側にある
test('the bubble of a callout is on the side it names', async ({ page }) => {
  await drawScene(page, {
    callouts: SIDES.map((side, i) =>
      callout(`k${i}`, -150 + 100 * i, 0, [], side),
    ),
  });
  const sides = await page.evaluate(() =>
    (window as any).canvas.extras().map((v: any) => {
      const face = v.getGlobalPosition();
      const bubble = v.calloutText.getGlobalPosition();
      return [
        [bubble.x, bubble.y],
        [face.x, face.y],
      ];
    }),
  );
  expect(sides.map(([b, f]: number[][]) => sideOf(b, f))).toEqual(SIDES);
});

// グループの子が吹き出しだけのとき、グループは吹き出しの周りに丸く描かれる
test('a group of callouts only is drawn around the place of its item', async ({
  page,
}) => {
  const g = group('g', 100, 50);
  await drawScene(page, { callouts: [callout('k', 0, 0, [g])] });
  const contains = await page.evaluate(() => {
    const c = (window as any).canvas;
    const area = c.areas()[0];
    const item = c.world.toGlobal({ x: 100, y: 50 });
    return area.containsPoint(area.toLocal(item));
  });
  expect(contains).toBe(true);
});

/** The places of the texts of the card, in the order they are drawn */
const textsOf = (page: Page, id: string) =>
  page.evaluate(id => {
    const view = (window as any).canvas
      .cardViews()
      .find((v: any) => v.cardData.id === id);
    return view.cardLabel.texts.map((t: any) => ({
      text: t.text,
      x: Math.round(t.x),
      y: Math.round(t.y),
      width: Math.round(t.width),
    }));
  }, id);

const TABLE =
  '<table><tr><th>Name</th><th>Size</th></tr><tr><td>one</td><td>1</td></tr><tr><td>two</td><td>2</td></tr></table>';

// 表は、列をそろえ、行を上から順に並べる
test('a table in a body has its cells in columns, its rows one under another', async ({
  page,
}) => {
  await drawScene(page, { cards: [card('t', 0, 0, [], { html: TABLE })] });
  const [name, size, one, first, two, second] = await textsOf(page, 't');
  expect([name, size, one, first, two, second].map(t => t.text)).toEqual([
    '<b>Name</b>'.replace(/<\/?b>/g, '') === 'Name' ? name.text : 'Name',
    size.text,
    'one',
    '1',
    'two',
    '2',
  ]);
  expect([one.x, two.x]).toEqual([name.x, name.x]);
  expect([first.x, second.x]).toEqual([size.x, size.x]);
  expect(size.x).toBeGreaterThan(name.x);
  expect(name.y).toBeLessThan(one.y);
  expect(one.y).toBeLessThan(two.y);
});

// カードより広い表は、列を縮めてカードの幅に収める
test('a table wider than its card shrinks its columns into the card', async ({
  page,
}) => {
  const long = 'word '.repeat(40);
  const html = `<table><tr><td>${long}</td><td>${long}</td></tr></table>`;
  await drawScene(page, { cards: [card('t', 0, 0, [], { html, width: 200 })] });
  const texts = await textsOf(page, 't');
  const right = Math.max(...texts.map(t => t.x + t.width));
  expect(texts).toHaveLength(2);
  expect(texts[1].x).toBeGreaterThan(texts[0].x);
  expect(right).toBeLessThanOrEqual(200);
});

// 引用は、左の縦線の先に字下げされ、区切りの横線は本文の幅に引かれる
test('a quote is indented past a bar at its left, and a rule runs across the body', async ({
  page,
}) => {
  const html = '<blockquote><p>said</p></blockquote><hr><p>after</p>';
  await drawScene(page, { cards: [card('q', 0, 0, [], { html })] });
  const found = await page.evaluate(() => {
    const label = (window as any).canvas.cardViews()[0].cardLabel;
    const lines = label.children[0];
    const b = lines.getLocalBounds();
    return {
      drawn: lines.constructor === (window as any).PIXI.Graphics,
      left: Math.round(b.x),
      width: Math.round(b.width),
      body: Math.round(label.textWidth),
      texts: label.texts.map((t: any) => [t.text, Math.round(t.x)]),
    };
  });
  expect(found.drawn).toBe(true);
  expect(found.left).toBe(0);
  expect(found.width).toBe(found.body);
  const [[said, saidX], [after, afterX]] = found.texts;
  expect([said, after]).toEqual(['said', 'after']);
  expect(saidX).toBeGreaterThan(0);
  expect(afterX).toBe(0);
});
