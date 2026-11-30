import { Page, expect } from '@playwright/test';
import { test } from './atlas-coverage';
import { drag, drawScene } from './atlas-alone';

// The grid of the background of the canvas, as of squared paper (#1411): brown lines one pixel
// thick, every 16 pixels of the screen at any zoom, over the color of the paper. The canvas
// alone; its pixels are read from a screenshot, as a page cannot read those of WebGL back.

/** The side of a cell of the grid, in pixels of the screen */
const CELL = 16;
/** The paper, and a line of the grid on it: `#8B5A2B` at 15% over `#f8f2e4` */
const PAPER = [248, 242, 228];
const LINE = [232, 219, 200];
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
 * The pixels of a strip of the page one pixel thick, each as what it shows: a line of the grid,
 * the paper, or something else. The strip runs right from (x, y), or down when it is `down`.
 */
async function strip(
  page: Page,
  [x, y]: [number, number],
  length: number,
  down = false,
): Promise<('line' | 'paper' | 'other')[]> {
  const shot = await page.screenshot({
    clip: down
      ? { x, y, width: 1, height: length }
      : { x, y, width: length, height: 1 },
  });
  return page.evaluate(
    async ([png, paper, line]) => {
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
      const seen: ('line' | 'paper' | 'other')[] = [];
      for (let i = 0; i < data.length; i += 4) {
        seen.push(
          is(i, line as number[])
            ? 'line'
            : is(i, paper as number[])
              ? 'paper'
              : 'other',
        );
      }
      return seen;
    },
    [shot.toString('base64'), PAPER, LINE] as const,
  );
}

/** Where the lines of the grid are in a strip: the places of its pixels that show one */
const lines = (seen: string[]): number[] =>
  seen.flatMap((what, i) => (what === 'line' ? [i] : []));

/**
 * Where the lines are in a strip of `length` pixels from the edge of the canvas, when one of
 * them passes through `through`: every 16 pixels, each `thick` pixels of the strip
 */
const every16 = (through: number, length: number, thick = 1): number[] => {
  const first = ((through % CELL) + CELL) % CELL;
  const places: number[] = [];
  for (let at = first; at < length; at += CELL) {
    for (let k = 0; k < thick && at + k < length; k += 1) places.push(at + k);
  }
  return places;
};

/** Rows and columns of the page that the cross at the origin and no line along them touch */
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
