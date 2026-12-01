import { Page, expect } from '@playwright/test';
import { resolve } from 'node:path';

// atlas.js alone in Chromium, on a page of its own, as a site draws it (#1310). The canvas is
// on the window as `canvas`, and what it asks of its page is kept in `calls`, in order. The
// places of what it draws are read from inside it, and the pointer is sent to them.

const web = (name: string) =>
  resolve(__dirname, '../../../../../../atlas/web', name);

/** A group a card or a callout is in, as the core gives it */
export interface Group {
  id: string;
  color: number;
  title: string;
  titleSide: string;
  opens: unknown;
  links: unknown[];
  icon: string | null;
  character?: string | null;
  drawSize?: number;
  x: number;
  y: number;
}

/** A group named `id` with its item at (x, y) of the group above it */
export const group = (
  id: string,
  x = 0,
  y = 0,
  more: Partial<Group> = {},
): Group => ({
  id,
  color: 0x4caf50,
  title: '',
  titleSide: 'top',
  opens: null,
  links: [],
  icon: null,
  x,
  y,
  ...more,
});

/** A plain card of the text `label`, its center at (x, y) of its group, in the groups */
export const card = (
  id: string,
  x: number,
  y: number,
  groups: Group[] = [],
  more: Record<string, unknown> = {},
) => ({
  id,
  label: id,
  html: `<p>${id}</p>`,
  links: [],
  linkOnly: false,
  isDir: false,
  isLink: true,
  isPlain: true,
  tone: 'plain',
  x,
  y,
  width: 0,
  height: 40,
  scale: 1,
  group: groups.at(-1)?.id ?? null,
  groups,
  icon: null,
  blob: null,
  iconSize: 0,
  iconDrawSize: 0,
  masked: false,
  ...more,
});

/** A face of a callout: a circle in an SVG of 64 pixels */
export const FACE =
  '<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64" viewBox="0 0 64 64"><circle cx="32" cy="32" r="28" fill="#fc6"/></svg>';

/** A callout of the key, its character at (x, y) of its group, its bubble on `side` */
export const callout = (
  key: string,
  x: number,
  y: number,
  groups: Group[] = [],
  side = 'top',
) => ({
  key,
  x,
  y,
  scale: 1,
  side,
  text: key,
  character: FACE,
  drawSize: 64,
  groups,
});

export interface Scene {
  cards?: unknown[];
  callouts?: unknown[];
  editable?: boolean;
  /**
   * What the dialog of a text answers on OK, as [side, text, color], the color null when it is
   * left out; none leaves it open
   */
  answer?: [string | null, string, string?];
}

/** A call the canvas made of its page: the name of the callback and what it was given */
export type Call = [string, ...unknown[]];

/**
 * A canvas of 600 by 400 pixels at the top left of the page, with the cards and the callouts
 * drawn. Every callback is kept in `calls`; the dialog of a text answers `answer` at once. The
 * dialog of the card `c` starts at red and that of a new card at white; no other card takes a
 * color.
 */
export async function drawScene(page: Page, scene: Scene): Promise<void> {
  await page.route('**/atlas-alone', route =>
    route.fulfill({
      contentType: 'text/html',
      body: '<!doctype html><body style="margin:0"><div id="host" style="width:600px;height:400px"></div></body>',
    }),
  );
  await page.goto('/atlas-alone');
  await page.addScriptTag({ path: web('pixi.min.js') });
  await page.addScriptTag({ path: web('atlas.js') });
  await page.evaluate(async scene => {
    const w = window as unknown as Record<string, any>;
    w.calls = [];
    const keep =
      (name: string) =>
      (...args: unknown[]) =>
        w.calls.push([name, ...args]);
    const canvas = new w.AtlasCanvas(
      document.getElementById('host'),
      keep('open'),
      keep('place'),
      keep('view'),
      0,
      0,
      1,
      {
        editable: scene.editable !== false,
        // No font to wait for: the titles take the font of the page
        titleFont: { family: 'none', url: 'data:,' },
      },
    );
    for (const name of [
      'Group',
      'Follow',
      'Move',
      'Ungroup',
      'Scale',
      'Resize',
      'GroupTitle',
      'AddCallout',
      'Callout',
      'Remove',
    ]) {
      canvas[`setOn${name}`](keep(name[0].toLowerCase() + name.slice(1)));
    }
    canvas.setOnCard(
      keep('addCard'),
      keep('editCard'),
      keep('deleteCard'),
      (id: string) => `body of ${id}`,
      (id: string | null) =>
        id === null ? '#FFFFFF' : id === 'c' ? '#FFCAC4' : null,
    );
    canvas.setOnText(
      (
        asked: unknown,
        done: (side: string | null, text: string, color: string | null) => void,
      ) => {
        w.calls.push(['text', asked]);
        if (scene.answer) {
          const [side, text, color] = scene.answer;
          done(side, text, color ?? null);
        }
      },
    );
    await canvas.ready;
    canvas.setCards(JSON.stringify(scene.cards ?? []));
    canvas.setCallouts(JSON.stringify(scene.callouts ?? []));
    w.canvas = canvas;
  }, scene);
  // The first frames are drawn, and the font of the titles has failed
  await page.waitForTimeout(300);
}

/** What the canvas has asked of its page so far, the calls of the view and the titles apart */
export const calls = (page: Page, names?: string[]): Promise<Call[]> =>
  page.evaluate(
    names =>
      ((window as any).calls as [string][]).filter(([name]) =>
        names ? names.includes(name) : name !== 'view',
      ),
    names,
  );

/** The point of the page at the center of the card */
export const cardAt = (page: Page, id: string): Promise<[number, number]> =>
  page.evaluate(id => {
    const view = (window as any).canvas
      .cardViews()
      .find((v: any) => v.cardData.id === id);
    const p = view.toGlobal({ x: view.cardWidth / 2, y: view.cardHeight / 2 });
    return [Math.round(p.x), Math.round(p.y)];
  }, id);

/** The point of the page at the center of the character of the callout */
export const calloutAt = (page: Page, key: string): Promise<[number, number]> =>
  page.evaluate(key => {
    const view = (window as any).canvas
      .extras()
      .find((v: any) => v.extraId === key);
    const p = view.toGlobal({ x: 0, y: 0 });
    return [Math.round(p.x), Math.round(p.y)];
  }, key);

/** The point of the page at the center of the bubble of the callout, on its text */
export const bubbleAt = (page: Page, key: string): Promise<[number, number]> =>
  page.evaluate(key => {
    const view = (window as any).canvas
      .extras()
      .find((v: any) => v.extraId === key);
    const p = view.calloutText.getGlobalPosition();
    return [Math.round(p.x), Math.round(p.y)];
  }, key);

/** The point of the page at a point of the canvas, counted from its center as the cards are */
export const worldAt = (
  page: Page,
  x: number,
  y: number,
): Promise<[number, number]> =>
  page.evaluate(
    ([x, y]) => {
      const p = (window as any).canvas.world.toGlobal({ x, y });
      return [Math.round(p.x), Math.round(p.y)];
    },
    [x, y],
  );

/** Whether the area of the group is under the point of the page */
export const inArea = (
  page: Page,
  groupId: string,
  [x, y]: [number, number],
): Promise<boolean> =>
  page.evaluate(
    ([groupId, x, y]) => {
      const area = (window as any).canvas
        .areas()
        .find((a: any) => a.label === groupId);
      return area.containsPoint(area.toLocal({ x, y }));
    },
    [groupId, x, y] as const,
  );

/** The names of the items of the menu that is open, none when it is closed */
export const menuItems = (page: Page): Promise<string[]> =>
  page.evaluate(() => {
    const menu = (window as any).canvas.menu;
    return menu
      ? menu.children.slice(1).map((item: any) => item.children[1].text)
      : [];
  });

/** Clicks the item of the open menu of that name */
export async function clickMenu(page: Page, name: string): Promise<void> {
  const items = await menuItems(page);
  expect(items).toContain(name);
  const [x, y] = await page.evaluate(i => {
    const item = (window as any).canvas.menu.children[1 + i];
    const p = item.toGlobal({ x: 20, y: 15 });
    return [Math.round(p.x), Math.round(p.y)];
  }, items.indexOf(name));
  await page.mouse.click(x, y);
}

/**
 * Drags from one point of the page to another in steps, holding the keys from before the press
 * to after the release
 */
export async function drag(
  page: Page,
  [fx, fy]: [number, number],
  [tx, ty]: [number, number],
  keys: string[] = [],
  button: 'left' | 'right' = 'left',
): Promise<void> {
  for (const key of keys) {
    await page.keyboard.down(key);
  }
  await page.mouse.move(fx, fy);
  await page.mouse.down({ button });
  await page.mouse.move((fx + tx) / 2, (fy + ty) / 2, { steps: 4 });
  await page.mouse.move(tx, ty, { steps: 4 });
  await page.mouse.up({ button });
  for (const key of [...keys].reverse()) {
    await page.keyboard.up(key);
  }
}
