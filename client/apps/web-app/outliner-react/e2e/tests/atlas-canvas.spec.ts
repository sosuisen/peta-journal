import { Page, expect } from '@playwright/test';
import { test } from './atlas-coverage';
import { resolve } from 'node:path';

// atlas.js alone in Chromium, on an empty page: what a press does before PixiJS has drawn the
// next frame. The page of the app is not needed, so the canvas is made here as a site makes it.

const web = (name: string) =>
  resolve(__dirname, '../../../../../../atlas/web', name);

/** A link of the body of a card that leads to a site */
const site = {
  text: 'site',
  link: { kind: 'Web', url: 'https://example.com/' },
};

/**
 * A plain card of the text `label`, its center at the middle of the canvas, with the HTML,
 * the links and the one link alone of its body as `body` gives them
 */
const plainCard = (id: string, label: string, body = {}) => ({
  id,
  label,
  html: `<p>${label}</p>`,
  links: [],
  linkOnly: false,
  ...body,
  isDir: false,
  isLink: true,
  isPlain: true,
  tone: 'plain',
  x: 0,
  y: 0,
  width: 0,
  height: 40,
  scale: 1,
  group: null,
  groups: [],
  icon: null,
  blob: null,
  iconSize: 0,
  iconDrawSize: 0,
  masked: false,
});

/**
 * An editable canvas over the whole page, with one card drawn, that keeps what it asks, the
 * links it follows and the pages it opens
 */
async function canvasWithCard(
  page: Page,
  card = plainCard('c', 'note'),
): Promise<void> {
  await page.route('**/atlas-alone', route =>
    route.fulfill({
      contentType: 'text/html',
      body: '<!doctype html><body style="margin:0"><div id="host" style="width:600px;height:400px"></div></body>',
    }),
  );
  await page.goto('/atlas-alone');
  await page.addScriptTag({ path: web('pixi.min.js') });
  await page.addScriptTag({ path: web('atlas.js') });
  await page.evaluate(async card => {
    const w = window as unknown as Record<string, any>;
    const host = document.getElementById('host') as HTMLElement;
    w.opened = [];
    w.followed = [];
    const canvas = new w.AtlasCanvas(
      host,
      (path: string) => w.opened.push(path),
      () => {},
      () => {},
      0,
      0,
      1,
      {
        // No font to wait for: the titles take the font of the page
        titleFont: { family: 'none', url: 'data:,' },
      },
    );
    w.asked = [];
    w.ungrouped = [];
    canvas.setOnUngroup((ids: string) => w.ungrouped.push(JSON.parse(ids)));
    canvas.setOnFollow((link: unknown) => w.followed.push(link));
    canvas.setOnText((asked: { name: string }) => w.asked.push(asked.name));
    canvas.setOnCard(
      () => {},
      () => {},
      () => {},
      () => 'note',
    );
    await canvas.ready;
    canvas.setCards(JSON.stringify([card]));
    w.canvas = canvas;
    w.testCard = card;
  }, card);
  // The first frames are drawn, and the font of the titles has failed
  await page.waitForTimeout(300);
}

// メニューは、開いたすぐ後の、まだ描いていない間の押下も受ける
test('a menu takes a click at once, before the next frame is drawn', async ({
  page,
}) => {
  await canvasWithCard(page);

  const asked = await page.evaluate(() => {
    const w = window as unknown as Record<string, any>;
    const element = w.canvas.app.canvas as HTMLCanvasElement;
    const box = element.getBoundingClientRect();
    const [x, y] = [box.left + box.width / 2, box.top + box.height / 2];
    const press = (type: string, px: number, py: number, button: number) =>
      element.dispatchEvent(
        new PointerEvent(type, {
          clientX: px,
          clientY: py,
          button,
          buttons: type === 'pointerdown' ? (button === 2 ? 2 : 1) : 0,
          pointerId: 1,
          pointerType: 'mouse',
          isPrimary: true,
          bubbles: true,
          cancelable: true,
        }),
      );
    // The right button on the card opens its menu, whose first item is Edit; in the same task,
    // the left button picks it
    press('pointerdown', x, y, 2);
    press('pointerup', x, y, 2);
    press('pointerdown', x + 70, y + 19, 0);
    press('pointerup', x + 70, y + 19, 0);
    return w.asked;
  });

  expect(asked).toEqual(['Edit']);
});

// カードを描き直したすぐ後の、まだ描いていない間の右クリックも、そのカードのメニューを開く
test('a card drawn again takes a right click at once, before the next frame is drawn', async ({
  page,
}) => {
  await canvasWithCard(page);

  const asked = await page.evaluate(() => {
    const w = window as unknown as Record<string, any>;
    const element = w.canvas.app.canvas as HTMLCanvasElement;
    const box = element.getBoundingClientRect();
    const [x, y] = [box.left + box.width / 2, box.top + box.height / 2];
    const press = (type: string, px: number, py: number, button: number) =>
      element.dispatchEvent(
        new PointerEvent(type, {
          clientX: px,
          clientY: py,
          button,
          buttons: type === 'pointerdown' ? (button === 2 ? 2 : 1) : 0,
          pointerId: 1,
          pointerType: 'mouse',
          isPrimary: true,
          bubbles: true,
          cancelable: true,
        }),
      );
    // A new list of cards comes, as after Add Card, and draws every card anew
    w.canvas.setCards(JSON.stringify([w.testCard]));
    press('pointerdown', x, y, 2);
    press('pointerup', x, y, 2);
    // The menu is drawn now; its first item is Edit for a card, Add Card for the canvas
    return new Promise(resolve =>
      requestAnimationFrame(() =>
        requestAnimationFrame(() => {
          press('pointerdown', x + 70, y + 19, 0);
          press('pointerup', x + 70, y + 19, 0);
          resolve(w.asked);
        }),
      ),
    );
  });

  expect(asked).toEqual(['Edit']);
});

// 書き戻した幅で描き直したカードも、文字の折り返しが変わらず、同じ高さである
test('a card drawn again from the width it wrote back wraps its text as before', async ({
  page,
}) => {
  await canvasWithCard(page, {
    ...plainCard('c', 'a note of the week'),
    height: 20,
  });

  const heights = await page.evaluate(() => {
    const w = window as unknown as Record<string, any>;
    w.canvas.setCards(JSON.stringify([w.testCard]));
    const first = w.canvas.data[0].height;
    // The data as the first drawing wrote its size back, as a site keeps it and draws it again
    w.canvas.setCards(JSON.stringify(w.canvas.data));
    return [first, w.canvas.data[0].height];
  });

  expect(heights[1]).toBe(heights[0]);
});

/** Presses at a point of the canvas, counted from its middle, with a button, at once */
async function pressAt(page: Page, dx: number, dy: number, button: number) {
  await page.evaluate(
    ([dx, dy, button]) => {
      const w = window as unknown as Record<string, any>;
      const element = w.canvas.app.canvas as HTMLCanvasElement;
      const box = element.getBoundingClientRect();
      const [x, y] = [
        box.left + box.width / 2 + dx,
        box.top + box.height / 2 + dy,
      ];
      for (const type of ['pointerdown', 'pointerup']) {
        element.dispatchEvent(
          new PointerEvent(type, {
            clientX: x,
            clientY: y,
            button,
            buttons: type === 'pointerdown' ? (button === 2 ? 2 : 1) : 0,
            pointerId: 1,
            pointerType: 'mouse',
            isPrimary: true,
            bubbles: true,
            cancelable: true,
          }),
        );
      }
    },
    [dx, dy, button],
  );
}

const kept = (page: Page, name: string) =>
  page.evaluate(
    name => (window as unknown as Record<string, unknown>)[name],
    name,
  );

// 本文が1つのリンクだけのカードは、文字のクリックでそのリンクを開く
test('a click on the text of a card whose body is one link alone follows the link', async ({
  page,
}) => {
  await canvasWithCard(
    page,
    plainCard('c', 'site', {
      html: '<p><a href="https://example.com/">site</a></p>',
      links: [site],
      linkOnly: true,
    }),
  );

  await pressAt(page, 0, 0, 0);

  expect(await kept(page, 'followed')).toEqual([site.link]);
});

// リンクのほかに文字もあるカードは、文字をクリックしても、リンクを開かない
test('a click on the text of a card with more than its link follows nothing', async ({
  page,
}) => {
  await canvasWithCard(
    page,
    plainCard('c', 'see site', {
      html: '<p>see <a href="https://example.com/">site</a></p>',
      links: [site],
    }),
  );

  await pressAt(page, 0, 0, 0);

  expect(await kept(page, 'followed')).toEqual([]);
});

// カードのメニューの、リンクを開く項目は、ページへのリンクならそのページを、ほかはリンクを開く
test('the items of the menu of a card open each link of its body', async ({
  page,
}) => {
  await canvasWithCard(
    page,
    plainCard('c', 'see A and site', {
      html: '<p>see <a>A</a> and <a href="https://example.com/">site</a></p>',
      links: [{ text: 'A', path: 'm/a' }, site],
    }),
  );

  // Edit, Remove from Atlas and Delete Card come first, each 30 pixels high below a margin of 4
  await pressAt(page, 0, 0, 2);
  await pressAt(page, 70, 4 + 3 * 30 + 15, 0);
  await pressAt(page, 0, 0, 2);
  await pressAt(page, 70, 4 + 4 * 30 + 15, 0);

  expect(await kept(page, 'opened')).toEqual(['m/a']);
  expect(await kept(page, 'followed')).toEqual([site.link]);
});

// 本文のHTMLから、ブロックを、その文字の見た目の印とともに読む
test('the blocks of a body are read from its HTML, with the looks of their text', async ({
  page,
}) => {
  await canvasWithCard(page);
  const html = [
    '<h2>Plan <em>soon</em></h2>',
    '<p>see <strong>bold</strong>, <del>old</del>, <code>x &lt;b&gt; y</code> and <a href="https://example.com/">site</a><br />',
    'next line</p>',
    '<ul>',
    '<li>one</li>',
    '<li><input type="checkbox" checked disabled>done',
    '<ol start="3">',
    '<li>deep</li>',
    '</ol>',
    '</li>',
    '</ul>',
    '<blockquote>',
    '<p>quoted <img src="/a.png" alt="a cat" /></p>',
    '</blockquote>',
    '<pre><code>let a = 1;',
    'let b = 2;',
    '</code></pre>',
    '<hr />',
    '<table>',
    '<thead>',
    '<tr><th>k</th><th>v</th></tr>',
    '</thead>',
    '<tbody>',
    '<tr><td>a</td><td><strong>1</strong></td></tr>',
    '</tbody>',
    '</table>',
  ].join('\n');

  const blocks = await page.evaluate(html => {
    const w = window as unknown as Record<string, any>;
    return w.mdBlocks(new DOMParser().parseFromString(html, 'text/html').body);
  }, html);

  const text = (text: string, more = {}) => ({
    kind: 'text',
    look: 'body',
    text,
    nest: [],
    ...more,
  });
  const cell = (text: string, header: boolean) => ({ text, header });
  expect(blocks).toEqual([
    text('Plan <i>soon</i>', { look: 'heading' }),
    text(
      'see <b>bold</b>, <s>old</s>, <code>x <​b> y</code> and <a>site</a>\nnext line',
    ),
    text('one', { nest: ['list'], marker: { text: '•', at: 0 } }),
    text('☑ done', { nest: ['list'], marker: { text: '•', at: 0 } }),
    text('deep', { nest: ['list', 'list'], marker: { text: '3.', at: 1 } }),
    text('quoted a cat', { nest: ['quote'] }),
    text('let a = 1;\nlet b = 2;', { look: 'code' }),
    { kind: 'rule', nest: [] },
    {
      kind: 'table',
      nest: [],
      rows: [
        [cell('k', true), cell('v', true)],
        [cell('a', false), cell('<b>1</b>', false)],
      ],
    },
  ]);
});

/** The texts of the card drawn, each with what draws its edge and its links */
const cardTexts = (page: Page) =>
  page.evaluate(() => {
    const w = window as unknown as Record<string, any>;
    const label = w.canvas.cardViews()[0].cardLabel;
    return label.texts.map((t: any) => ({
      text: t.text,
      plainText: t.constructor === w.PIXI.Text,
      edge: { color: t.style.stroke.color, width: t.style.stroke.width },
      link: t.style.tagStyles.a.fill,
    }));
  });

// カードの本文は、ブロックごとの Text で描き、文字には白い縁があり、リンクはリンクの色である
test('the body of a card is drawn as a Text a block, with a white edge and links in their color', async ({
  page,
}) => {
  await canvasWithCard(
    page,
    plainCard('c', 'Plan', {
      html: '<h2>Plan</h2>\n<p>see <a href="https://example.com/">site</a></p>\n',
      links: [site],
    }),
  );

  expect(await cardTexts(page)).toEqual(
    ['Plan', 'see <a>site</a>'].map(text => ({
      text,
      plainText: true,
      edge: { color: 0xffffff, width: 3 },
      link: 0x1d4ed8,
    })),
  );
});

// 本文がカード自身のリンクだけのカードは、リンクもカードの色調の色である
test('a body that is only the own link of a card keeps the color of its tone', async ({
  page,
}) => {
  await canvasWithCard(page, {
    ...plainCard('c', 'gone', {
      html: '<p><a>gone</a></p>\n',
      linkOnly: true,
    }),
    isPlain: false,
    tone: 'missing',
  });

  expect((await cardTexts(page)).map(t => t.link)).toEqual([0x888888]);
});

/**
 * Where the body of the card drawn lies in its card: the room at its left and at its right,
 * the padding of a card, and how the lines of each of its texts are aligned
 */
const cardBodyPlace = (page: Page) =>
  page.evaluate(() => {
    const w = window as unknown as Record<string, any>;
    const view = w.canvas.cardViews()[0];
    const label = view.cardLabel;
    const left = label.position.x - label.pivot.x;
    return {
      left,
      right: view.cardWidth - left - label.textWidth,
      // A constant of atlas.js, which a script of the page reads by its name
      padding: (0, eval)('CARD_PADDING') as number,
      aligns: label.texts.map((t: any) => t.style.align) as string[],
    };
  });

// 段落と見出しは、文字より幅の広いカードでも、カードの左の余白から始まる（#1339）
test('the paragraphs and the headings of a card wider than its text start at its left', async ({
  page,
}) => {
  await canvasWithCard(page, {
    ...plainCard('c', 'Plan', { html: '<h2>Plan</h2>\n<p>a</p>\n' }),
    width: 300,
  });

  const place = await cardBodyPlace(page);
  expect(place.left).toBe(place.padding);
  expect(place.right).toBeGreaterThan(place.left);
  expect(place.aligns).toEqual(['left', 'left']);
});

// 本文が1つのリンクだけのカードは、文字をカードの真ん中に置く（#1339）
test('a body that is one link alone is centered in a card wider than its text', async ({
  page,
}) => {
  await canvasWithCard(page, {
    ...plainCard('c', 'site', {
      html: '<p><a href="https://example.com/">site</a></p>\n',
      links: [site],
      linkOnly: true,
    }),
    width: 300,
  });

  const place = await cardBodyPlace(page);
  expect(place.right).toBeCloseTo(place.left);
  expect(place.left).toBeGreaterThan(place.padding);
  expect(place.aligns).toEqual(['center']);
});

/** The group a card of `resizable` lies in, with its item at the middle of the canvas */
const group = {
  id: 'G',
  color: '#CFE3FF',
  title: null,
  titleSide: null,
  opens: null,
  links: [],
  icon: null,
  character: null,
  drawSize: 100,
  x: 0,
  y: 0,
};

/**
 * A canvas with a card of 100 by 40 at its middle, in a group, that keeps what onResize gives.
 * The canvas is at the top left of the page, 600 by 400, so the corners of the card lie at
 * 250,180 and 350,220 of the page.
 */
async function resizable(page: Page) {
  await canvasWithCard(page, {
    ...plainCard('c', 'note'),
    width: 100,
    height: 40,
    sized: true,
    group: 'G',
    groups: [group],
  });
  await page.evaluate(() => {
    const w = window as unknown as Record<string, any>;
    // Not `resized`: atlas.js has a function of that name, which a script of the page sees
    w.resizes = [];
    w.canvas.setOnResize((...args: unknown[]) => w.resizes.push(args));
  });
  // A click selects the card, and its handles show from the next frame
  await page.mouse.click(300, 200);
  await page.waitForTimeout(100);
}

/** The width and the height of the outline of the group, on the canvas */
const groupSize = (page: Page) =>
  page.evaluate(() => {
    const w = window as unknown as Record<string, any>;
    const { width, height } = w.canvas.frames.get('G').area.getLocalBounds();
    return { width, height };
  });

// 選んだカードの角をドラッグすると、反対の角は動かずに、幅と高さが変わる。中心と大きさがonResizeで渡る
test('a drag of a corner of a selected card resizes it, and the opposite corner stays', async ({
  page,
}) => {
  await resizable(page);

  await page.mouse.move(350, 220);
  await page.mouse.down();
  await page.mouse.move(380, 240, { steps: 3 });
  await page.mouse.up();

  const resized = await page.evaluate(
    () => (window as unknown as Record<string, any>).resizes,
  );
  expect(resized).toEqual([['c', 15, 10, 130, 60]]);
});

// 辺をドラッグすると、その向きの大きさだけが変わる。カーソルは向きに合わせて変わる
test('a drag of an edge resizes the card across it only, with the cursor of its way', async ({
  page,
}) => {
  await resizable(page);

  await page.mouse.move(250, 200);
  const cursor = await page.evaluate(
    () =>
      (window as unknown as Record<string, any>).canvas.app.canvas.style.cursor,
  );
  await page.mouse.down();
  await page.mouse.move(230, 210, { steps: 3 });
  await page.mouse.up();

  const resized = await page.evaluate(
    () => (window as unknown as Record<string, any>).resizes,
  );
  expect(cursor).toBe('ew-resize');
  expect(resized).toEqual([['c', -10, 0, 120, 40]]);
});

// 大きさを変えている間、グループの輪郭は、カードの新しい大きさに合わせて描き直され、広がる
test('the outline of the group of a card follows the card while it is resized', async ({
  page,
}) => {
  await resizable(page);
  const before = await groupSize(page);

  await page.mouse.move(350, 220);
  await page.mouse.down();
  await page.mouse.move(400, 260, { steps: 3 });
  const during = await groupSize(page);
  await page.mouse.up();

  // The outline is a rounded shape around the card, not its box: it grows by about as much
  expect(during.width).toBeGreaterThan(before.width + 40);
  expect(during.height).toBeGreaterThan(before.height + 30);
});

// ハンドルの大きさは、ズームによらず、画面で同じである
test('the handles of a selected card are as large on the screen at any zoom', async ({
  page,
}) => {
  await resizable(page);
  const onScreen = () =>
    page.evaluate(() => {
      const w = window as unknown as Record<string, any>;
      const view = w.canvas.cardViews()[0];
      const corner = view.cardHandles.children.find(
        (h: any) => h.way.dx !== 0 && h.way.dy !== 0,
      );
      return corner.getBounds().width;
    });
  const atOne = await onScreen();

  await page.evaluate(() => {
    const w = window as unknown as Record<string, any>;
    w.canvas.zoomTo(2.5, 300, 200);
  });

  expect(await onScreen()).toBeCloseTo(atOne, 1);
});

// 子が1つのグループ（#1316）
/** The group `g`, whose item lies at the given place of the canvas */
const groupAt = (x: number, y: number) => ({
  id: 'g',
  color: 0x88aaff,
  title: '',
  titleSide: 'top',
  opens: null,
  links: [],
  icon: null,
  character: null,
  drawSize: 0,
  x,
  y,
});

/** The card `c`, the one child of the group `g` whose item lies at `group`, at `x, y` from it */
const onlyChild = (group: [number, number], x: number, y: number) => ({
  ...plainCard('c', 'note'),
  x,
  y,
  group: 'g',
  groups: [groupAt(...group)],
});

/**
 * Draws the cards anew, and gives the blob of the group `g`: its bounds in the frame of the
 * group, whose origin is the place of its item, whether it holds that place, and where the
 * frame lies on the canvas
 */
async function blobOf(page: Page, card: object) {
  return page.evaluate(card => {
    const w = window as unknown as Record<string, any>;
    w.canvas.setCards(JSON.stringify([card]));
    const frame = w.canvas.frames.get('g');
    const { x, y, width, height } = frame.area.getLocalBounds();
    return {
      bounds: [x, y, width, height].map(Math.round),
      holdsItem: frame.area.containsPoint({ x: 0, y: 0 }),
      frame: [frame.x, frame.y],
    };
  }, card);
}

// 子が1つのグループのblobは、子だけでなく、親の位置も含む
test('the blob of a group of one card holds the place of its item too', async ({
  page,
}) => {
  const card = onlyChild([100, 50], 0, 150);
  await canvasWithCard(page, card);

  expect((await blobOf(page, card)).holdsItem).toBe(true);
});

// 子が1つのグループで子を動かすと、親の位置は動かないので、blobの形が変わる
test('a card moved alone in its group changes the shape of the blob, as the place of the item stays', async ({
  page,
}) => {
  const below = onlyChild([100, 50], 0, 150);
  await canvasWithCard(page, below);

  const tall = await blobOf(page, below);
  const wide = await blobOf(page, onlyChild([100, 50], 150, 0));

  // The width and the height: the bounds of a blob that kept its shape only lie elsewhere
  expect(tall.bounds.slice(2)).not.toEqual(wide.bounds.slice(2));
});

// 親を動かすと、子も一緒に動く。blobの位置は変わるが、形は変わらない
test('a group moved with its card moves its blob and keeps its shape', async ({
  page,
}) => {
  const here = onlyChild([100, 50], 0, 150);
  await canvasWithCard(page, here);

  const before = await blobOf(page, here);
  const after = await blobOf(page, onlyChild([-80, 20], 0, 150));

  expect(after.bounds).toEqual(before.bounds);
  expect([before.frame, after.frame]).toEqual([
    [100, 50],
    [-80, 20],
  ]);
});

// Ctrlを押したドラッグで、子が1つのグループの子を、blobの外へ出すと、グループから出る（#1303）。blobが親の位置を含んでも変わらない
test('a card dragged with Ctrl out of the blob of its group of one card leaves the group', async ({
  page,
}) => {
  // The card lies at the middle of the canvas, its item 100 above it
  await canvasWithCard(page, onlyChild([0, -100], 0, 100));
  const box = await page.locator('#host canvas').boundingBox();
  const [x, y] = [box!.x + box!.width / 2, box!.y + box!.height / 2];

  await page.keyboard.down('Control');
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + 200, y + 150, { steps: 10 });
  await page.mouse.up();
  await page.keyboard.up('Control');

  expect(await page.evaluate(() => (window as any).ungrouped)).toEqual([['c']]);
});
