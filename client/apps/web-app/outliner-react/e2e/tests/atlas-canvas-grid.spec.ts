import { Page, expect } from '@playwright/test';
import { test } from './atlas-coverage';
import { card, drag, drawScene } from './atlas-alone';

// The grid of the background of the canvas, as of squared paper (#1411): brown lines one pixel
// thick, every 16 pixels of the screen at any zoom, over the color of the paper. The canvas
// alone; its pixels are read from a screenshot, as a page cannot read those of WebGL back.

/** The side of a cell of the grid, in pixels of the screen */
const CELL = 16;
/** The paper, and a line of the grid on it: `#8B5A2B` at 15% over `#f8f2e4` */
const PAPER = [248, 242, 228];
const LINE = [232, 219, 200];
const WHITE = [255, 255, 255];
/** What a pixel of the page shows */
type Seen = 'line' | 'paper' | 'white' | 'other';
/** The canvas of `drawScene` */
const WIDTH = 600;
const HEIGHT = 400;

/** The place of the origin of the cards on the page */
const origin = (page: Page): Promise<{ x: number; y: number }> =>
  page.evaluate(() => {
    const { x, y } = (window as any).canvas.world;
    return { x, y };
  });

/**
 * The pixels of a strip of the page, each as what it shows: a line of the grid, the paper, the
 * white of a card, or something else. The strip runs right from (x, y) for `length` pixels of
 * the screen, or down when it is `down`. It is one pixel of the device thick, and counted in the
 * pixels of the device, as a screenshot is.
 */
async function strip(
  page: Page,
  [x, y]: [number, number],
  length: number,
  down = false,
): Promise<Seen[]> {
  const shot = await page.screenshot({
    clip: down
      ? { x, y, width: 1, height: length }
      : { x, y, width: length, height: 1 },
  });
  return page.evaluate(
    async ([png, colors, down]) => {
      const bytes = Uint8Array.from(atob(png as string), c => c.charCodeAt(0));
      const image = await createImageBitmap(
        new Blob([bytes], { type: 'image/png' }),
      );
      const canvas = new OffscreenCanvas(image.width, image.height);
      const context = canvas.getContext('2d');
      if (context === null) throw new Error('no 2d context');
      context.drawImage(image, 0, 0);
      const { data } = context.getImageData(0, 0, image.width, image.height);
      // The colors of a screenshot may be off by one
      const is = (i: number, rgb: number[]) =>
        rgb.every((c, k) => Math.abs(data[i + k] - c) <= 1);
      const seen: string[] = [];
      // The first row or column of the screenshot, which is thicker on a denser screen
      const step = down ? image.width : 1;
      const length = down ? image.height : image.width;
      for (let n = 0; n < length; n += 1) {
        const i = 4 * n * step;
        seen.push(colors.find(([, rgb]) => is(i, rgb))?.[0] ?? 'other');
      }
      return seen as Seen[];
    },
    [
      shot.toString('base64'),
      [
        ['line', LINE],
        ['paper', PAPER],
        ['white', WHITE],
      ] as [Seen, number[]][],
      down,
    ] as const,
  );
}

/** Where the lines of the grid are in a strip: the places of its pixels that show one */
const lines = (seen: string[]): number[] =>
  seen.flatMap((what, i) => (what === 'line' ? [i] : []));

/**
 * Where the lines are in a strip of `length` pixels from the edge of the canvas, when one of
 * them passes through `through`: every 16 pixels
 */
const every16 = (through: number, length: number): number[] => {
  const first = ((through % CELL) + CELL) % CELL;
  const places: number[] = [];
  for (let at = first; at < length; at += CELL) places.push(at);
  return places;
};

/**
 * A row and a column of the page away from the cross at the origin, and along no line of the
 * grid while the view is where it starts
 */
const ROW = 100;
const COLUMN = 100;

// 背景には、16pxごとに、地の色に茶色を薄く重ねた色の線が、縦と横に出る。線はカードの原点を通る。線の間は地の色のままである
test('the background shows a line of brown on the paper every 16 pixels each way, through the origin of the cards', async ({
  page,
}) => {
  await drawScene(page, {});
  const at = await origin(page);

  const across = await strip(page, [0, ROW], WIDTH);
  const down = await strip(page, [COLUMN, 0], HEIGHT, true);

  expect(lines(across)).toEqual(every16(at.x, WIDTH));
  expect(lines(down)).toEqual(every16(at.y, HEIGHT));
  // Nothing else is drawn between the lines
  expect(across.filter(what => what === 'other')).toEqual([]);
  expect(down.filter(what => what === 'other')).toEqual([]);
});

// 何もない所をドラッグしてビューを動かすと、方眼の線も同じだけ動く
test('the lines of the grid move as far as the view when it is dragged', async ({
  page,
}) => {
  await drawScene(page, {});
  const before = await origin(page);

  // Not a whole number of cells either way
  await drag(page, [150, 150], [187, 129]);

  const after = await origin(page);
  expect([after.x - before.x, after.y - before.y]).toEqual([37, -21]);
  await expect
    .poll(async () => lines(await strip(page, [0, ROW], WIDTH)))
    .toEqual(every16(after.x, WIDTH));
  await expect
    .poll(async () => lines(await strip(page, [COLUMN, 0], HEIGHT, true)))
    .toEqual(every16(after.y, HEIGHT));
});

// ホイールで拡大しても、線の間隔は16pxのままである。方眼は大きくならず、カードの原点に付いて動くだけである
test('the cells of the grid stay 16 pixels wide when the wheel scales the view, and a line stays on the origin', async ({
  page,
}) => {
  await drawScene(page, {});
  const before = await origin(page);

  // Away from the origin, which the zoom then moves
  await page.mouse.move(150, 150);
  await page.mouse.wheel(0, -200);

  await expect
    .poll(() => page.evaluate(() => (window as any).canvas.zoom))
    .toBeGreaterThan(1.3);
  const after = await origin(page);
  const cell = (at: number) => ((at % CELL) + CELL) % CELL;
  expect(cell(after.x)).not.toBe(cell(before.x));
  expect(cell(after.y)).not.toBe(cell(before.y));
  await expect
    .poll(async () => lines(await strip(page, [0, ROW], WIDTH)))
    .toEqual(every16(after.x, WIDTH));
  await expect
    .poll(async () => lines(await strip(page, [COLUMN, 0], HEIGHT, true)))
    .toEqual(every16(after.y, HEIGHT));
});

// キャンバスが大きくなると、方眼は新しい大きさの全体を覆う。原点は真ん中のままで、線は原点を通る
test('the grid covers the whole canvas after its host has grown', async ({
  page,
}) => {
  await drawScene(page, {});
  const [width, height] = [900, 500];

  await page.evaluate(
    ([width, height]) => {
      const host = document.getElementById('host') as HTMLElement;
      host.style.width = `${width}px`;
      host.style.height = `${height}px`;
    },
    [width, height],
  );

  await expect.poll(() => origin(page)).toEqual({ x: 450, y: 250 });
  // To the right edge and to the bottom edge, past where the canvas ended before
  await expect
    .poll(async () => lines(await strip(page, [0, HEIGHT + 50], width)))
    .toEqual(every16(450, width));
  await expect
    .poll(async () => lines(await strip(page, [WIDTH + 200, 0], height, true)))
    .toEqual(every16(250, height));
});

// キャンバスを終えると、方眼のテクスチャも捨てられる。ページを開き直すたびに残らない
test('the texture of the grid is destroyed with its canvas', async ({
  page,
}) => {
  await drawScene(page, {});

  const destroyed = await page.evaluate(() => {
    const canvas = (window as any).canvas;
    const source = canvas.grid.texture.source;
    canvas.destroy();
    return source.destroyed;
  });

  expect(destroyed).toBe(true);
});

// 画面の解像度が高い（devicePixelRatioが2や1.5の）とき、線は画面の画素2つ分の太さで、ぼやけない。画素の半分だけずれる所へビューを動かしても、線は画素にそろう。線の色と地の色のほかの色は出ない
for (const ratio of [2, 1.5]) {
  test.describe(`on a screen of ${ratio} pixels of the device to one`, () => {
    test.use({ deviceScaleFactor: ratio });

    test('a line of the grid is two pixels of the device thick and not blurred, wherever the view is', async ({
      page,
    }) => {
      await drawScene(page, {});
      // A screenshot is in the pixels of the device. A line starts at the pixel of the device
      // nearest to where it passes through the origin.
      const thick = (through: number, length: number) =>
        every16(through, length).flatMap(at => {
          const first = Math.round(at * ratio);
          return [first, first + 1].filter(i => i < length * ratio);
        });
      const sharp = async () => {
        const at = await origin(page);
        const across = await strip(page, [0, ROW], WIDTH);
        const down = await strip(page, [COLUMN, 0], HEIGHT, true);
        return (
          across.length === ratio * WIDTH &&
          String(lines(across)) === String(thick(at.x, WIDTH)) &&
          String(lines(down)) === String(thick(at.y, HEIGHT)) &&
          // A blurred line would show colors between that of a line and that of the paper
          !across.includes('other') &&
          !down.includes('other')
        );
      };

      await expect.poll(sharp).toBe(true);
      // By an odd number of pixels of the screen each way: half a pixel of the device at a
      // ratio of 1.5. No line comes to lie along the strips.
      await drag(page, [150, 150], [187, 123]);
      await expect.poll(sharp).toBe(true);
    });
  });
}

// 白いノーマルカードは、方眼の上で見分けられる。カードの中は白一色で、線はカードの下に隠れる。カードのすぐ外には、地の色と線が出る
test('a white plain card stands out on the grid, which it hides', async ({
  page,
}) => {
  // The blob of a plain card, as the core draws it in the color of the card: here a white box
  const blob =
    '<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10" viewBox="0 0 10 10" preserveAspectRatio="none"><rect width="10" height="10" fill="#FFFFFF"/></svg>';
  await drawScene(page, {
    cards: [card('w', 0, 0, [], { blob, sized: true, width: 160, height: 40 })],
  });
  // A row of pixels just under the top edge of the card, above its text, and along no line
  const [left, top, width] = await page.evaluate(() => {
    const view = (window as any).canvas.cardViews()[0];
    const p = view.toGlobal({ x: 0, y: 0 });
    return [Math.round(p.x), Math.round(p.y), view.cardWidth];
  });
  const row = top + 5;
  expect(width).toBe(160);

  // Lines of the grid would cross the card every 16 pixels
  await expect
    .poll(async () => [...new Set(await strip(page, [left + 4, row], 152))])
    .toEqual(['white']);
  const beside = await strip(page, [left - 104, row], 100);
  expect([...new Set(beside)].sort()).toEqual(['line', 'paper']);
  expect(lines(beside).length).toBeGreaterThanOrEqual(6);
});

// 書き換えられないキャンバス（公開サイト）にも方眼が出る。右ボタンのドラッグでビューを動かすと、線も同じだけ動く
test('a canvas that is not editable shows the grid too, and it moves with a drag of the right button', async ({
  page,
}) => {
  await drawScene(page, { editable: false });
  const before = await origin(page);
  expect(lines(await strip(page, [0, ROW], WIDTH))).toEqual(
    every16(before.x, WIDTH),
  );

  await drag(page, [150, 150], [187, 123], [], 'right');

  const after = await origin(page);
  expect([after.x - before.x, after.y - before.y]).toEqual([37, -27]);
  await expect
    .poll(async () => lines(await strip(page, [0, ROW], WIDTH)))
    .toEqual(every16(after.x, WIDTH));
});
